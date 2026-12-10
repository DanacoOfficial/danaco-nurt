// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::convert
// Responsibility:   Conversions of values: LanguagePrimitives rules, text, truth, types.
// Dependencies:     nurt_ps_syntax, num_bigint, rust_decimal, fancy_regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Conversions of values.
//!
//! The rules follow `LanguagePrimitives.ConvertTo` of PowerShell 7: numbers
//! convert among each other with banker's rounding and range checks, text
//! converts to numbers with hexadecimal, binary and multiplier forms, any
//! value converts to `[bool]`, collections convert to text through `$OFS`,
//! and hashtables convert to custom objects and to emulated classes.

use std::str::FromStr;
use std::sync::Arc;

use num_bigint::BigInt;
use nurt_ps_syntax::Span;
use nurt_ps_syntax::ast::TypeName;
use rust_decimal::Decimal;

use crate::error::{ErrorCategory, RuntimeError};
use crate::interp::Interp;
use crate::lang_types::array_type_of;
use crate::numfmt;
use crate::psobject::PsObject;
use crate::types::{TypeKind, TypeRef};
use crate::value::{
    DateTimeKind, EnumValue, PsArray, PsDateTime, PsHashtable, PsTimeSpan, ScriptBlockValue, Value,
    fold_case,
};

/// A primitive type the conversion knows by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Prim {
    /// `System.Boolean`.
    Bool,
    /// `System.SByte`.
    SByte,
    /// `System.Byte`.
    Byte,
    /// `System.Int16`.
    Int16,
    /// `System.UInt16`.
    UInt16,
    /// `System.Int32`.
    Int32,
    /// `System.UInt32`.
    UInt32,
    /// `System.Int64`.
    Int64,
    /// `System.UInt64`.
    UInt64,
    /// `System.Single`.
    Single,
    /// `System.Double`.
    Double,
    /// `System.Decimal`.
    Decimal,
    /// `System.Numerics.BigInteger`.
    BigInt,
    /// `System.Char`.
    Char,
    /// `System.String`.
    Str,
    /// `System.DateTime`.
    DateTime,
    /// `System.TimeSpan`.
    TimeSpan,
    /// `SwitchParameter`.
    Switch,
    /// `System.Object`.
    Object,
    /// `System.Void`.
    Void,
}

/// The primitive named `full_name`.
pub(crate) fn prim_of(full_name: &str) -> Option<Prim> {
    Some(match full_name {
        "System.Boolean" => Prim::Bool,
        "System.SByte" => Prim::SByte,
        "System.Byte" => Prim::Byte,
        "System.Int16" => Prim::Int16,
        "System.UInt16" => Prim::UInt16,
        "System.Int32" => Prim::Int32,
        "System.UInt32" => Prim::UInt32,
        "System.Int64" => Prim::Int64,
        "System.UInt64" => Prim::UInt64,
        "System.Single" => Prim::Single,
        "System.Double" => Prim::Double,
        "System.Decimal" => Prim::Decimal,
        "System.Numerics.BigInteger" => Prim::BigInt,
        "System.Char" => Prim::Char,
        "System.String" => Prim::Str,
        "System.DateTime" => Prim::DateTime,
        "System.TimeSpan" => Prim::TimeSpan,
        "System.Management.Automation.SwitchParameter" => Prim::Switch,
        "System.Object" => Prim::Object,
        "System.Void" => Prim::Void,
        _ => return None,
    })
}

impl Prim {
    /// Full .NET name.
    pub(crate) fn full_name(self) -> &'static str {
        match self {
            Prim::Bool => "System.Boolean",
            Prim::SByte => "System.SByte",
            Prim::Byte => "System.Byte",
            Prim::Int16 => "System.Int16",
            Prim::UInt16 => "System.UInt16",
            Prim::Int32 => "System.Int32",
            Prim::UInt32 => "System.UInt32",
            Prim::Int64 => "System.Int64",
            Prim::UInt64 => "System.UInt64",
            Prim::Single => "System.Single",
            Prim::Double => "System.Double",
            Prim::Decimal => "System.Decimal",
            Prim::BigInt => "System.Numerics.BigInteger",
            Prim::Char => "System.Char",
            Prim::Str => "System.String",
            Prim::DateTime => "System.DateTime",
            Prim::TimeSpan => "System.TimeSpan",
            Prim::Switch => "System.Management.Automation.SwitchParameter",
            Prim::Object => "System.Object",
            Prim::Void => "System.Void",
        }
    }

    /// Whether the primitive is a number type.
    pub(crate) fn is_numeric(self) -> bool {
        !matches!(
            self,
            Prim::Bool
                | Prim::Char
                | Prim::Str
                | Prim::DateTime
                | Prim::TimeSpan
                | Prim::Switch
                | Prim::Object
                | Prim::Void
        )
    }

    /// Returns the range of the primitive type.
    fn range(self) -> Option<(i128, i128)> {
        Some(match self {
            Prim::SByte => (i128::from(i8::MIN), i128::from(i8::MAX)),
            Prim::Byte => (0, i128::from(u8::MAX)),
            Prim::Int16 => (i128::from(i16::MIN), i128::from(i16::MAX)),
            Prim::UInt16 => (0, i128::from(u16::MAX)),
            Prim::Int32 => (i128::from(i32::MIN), i128::from(i32::MAX)),
            Prim::UInt32 => (0, i128::from(u32::MAX)),
            Prim::Int64 => (i128::from(i64::MIN), i128::from(i64::MAX)),
            Prim::UInt64 => (0, i128::from(u64::MAX)),
            _ => return None,
        })
    }

    /// Returns the overflow message of the primitive type.
    fn overflow_text(self) -> &'static str {
        match self {
            Prim::SByte => "Value was either too large or too small for a SByte.",
            Prim::Byte => "Value was either too large or too small for an unsigned byte.",
            Prim::Int16 => "Value was either too large or too small for an Int16.",
            Prim::UInt16 => "Value was either too large or too small for a UInt16.",
            Prim::Int32 => "Value was either too large or too small for an Int32.",
            Prim::UInt32 => "Value was either too large or too small for a UInt32.",
            Prim::Int64 => "Value was either too large or too small for an Int64.",
            Prim::UInt64 => "Value was either too large or too small for a UInt64.",
            Prim::Decimal => "Value was either too large or too small for a Decimal.",
            _ => "Arithmetic operation resulted in an overflow.",
        }
    }

    /// Wraps `value`, known to be in range, in the variant of the type.
    pub(crate) fn make_int(self, value: i128) -> Value {
        match self {
            Prim::SByte => Value::SByte(num_traits::AsPrimitive::<i8>::as_(value)),
            Prim::Byte => Value::Byte(num_traits::AsPrimitive::<u8>::as_(value)),
            Prim::Int16 => Value::Int16(num_traits::AsPrimitive::<i16>::as_(value)),
            Prim::UInt16 => Value::UInt16(num_traits::AsPrimitive::<u16>::as_(value)),
            Prim::Int32 => Value::Int32(num_traits::AsPrimitive::<i32>::as_(value)),
            Prim::UInt32 => Value::UInt32(num_traits::AsPrimitive::<u32>::as_(value)),
            Prim::Int64 => Value::Int64(num_traits::AsPrimitive::<i64>::as_(value)),
            _ => Value::UInt64(num_traits::AsPrimitive::<u64>::as_(value)),
        }
    }
}

/// The integer a value holds, for the integer types.
pub(crate) fn int_of(value: &Value) -> Option<i128> {
    Some(match value {
        Value::SByte(v) => i128::from(*v),
        Value::Byte(v) => i128::from(*v),
        Value::Int16(v) => i128::from(*v),
        Value::UInt16(v) => i128::from(*v),
        Value::Int32(v) => i128::from(*v),
        Value::UInt32(v) => i128::from(*v),
        Value::Int64(v) => i128::from(*v),
        Value::UInt64(v) => i128::from(*v),
        _ => return None,
    })
}

/// The number a value holds as a double, for every number type.
pub(crate) fn float_of(value: &Value) -> Option<f64> {
    match value {
        Value::Single(v) => Some(f64::from(*v)),
        Value::Double(v) => Some(*v),
        Value::Decimal(v) => v.to_string().parse::<f64>().ok(),
        Value::BigInt(v) => v.to_string().parse::<f64>().ok(),
        other => int_of(other).map(|v| v as f64),
    }
}

/// Rounds half to even and converts to an integer, `None` when it does not
/// fit in 128 bits or is not a number.
pub(crate) fn round_to_i128(value: f64) -> Option<i128> {
    let rounded = value.round_ties_even();
    if !rounded.is_finite() || rounded.abs() > 1.0e38 {
        return None;
    }
    Some(num_traits::AsPrimitive::<i128>::as_(rounded))
}

/// Returns the multiplier of the numeric suffix.
fn multiplier_of(suffix: &str) -> Option<i128> {
    Some(match suffix.to_ascii_lowercase().as_str() {
        "kb" => 1 << 10,
        "mb" => 1 << 20,
        "gb" => 1 << 30,
        "tb" => 1 << 40,
        "pb" => 1 << 50,
        _ => return None,
    })
}

/// Parses text as the number conversion does: hexadecimal `0x1F`, binary
/// `0b101`, decimal with fraction and exponent, and the multipliers `kb mb
/// gb tb pb`. Integers that fit in 32 bits are `[int]`, then `[long]`, then
/// `[double]`.
pub(crate) fn parse_number_text(text: &str) -> Option<Value> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (negative, body) = match (trimmed.strip_prefix('-'), trimmed.strip_prefix('+')) {
        (Some(rest), _) => (true, rest),
        (None, Some(rest)) => (false, rest),
        (None, None) => (false, trimmed),
    };
    if body.is_empty() {
        return None;
    }
    let lower = body.to_ascii_lowercase();
    let radix_digits = if let Some(rest) = lower.strip_prefix("0x") {
        Some((16, rest))
    } else {
        lower.strip_prefix("0b").map(|rest| (2, rest))
    };
    if let Some((radix, digits)) = radix_digits {
        if digits.is_empty() {
            return None;
        }
        let value = u128::from_str_radix(digits, radix).ok()?;
        let wide = digits.len() > if radix == 16 { 8 } else { 32 };
        let signed: i128 = if value <= u128::from(u32::MAX) && !wide {
            i128::from(num_traits::AsPrimitive::<i32>::as_(
                num_traits::AsPrimitive::<u32>::as_(value),
            ))
        } else if value <= u128::from(u64::MAX) {
            i128::from(num_traits::AsPrimitive::<i64>::as_(
                num_traits::AsPrimitive::<u64>::as_(value),
            ))
        } else {
            return None;
        };
        let signed = if negative { -signed } else { signed };
        return Some(match i32::try_from(signed) {
            Ok(v) => Value::Int32(v),
            Err(_) => match i64::try_from(signed) {
                Ok(v) => Value::Int64(v),
                Err(_) => return None,
            },
        });
    }
    let split = lower
        .char_indices()
        .find(|(_, c)| c.is_ascii_alphabetic() && *c != 'e')
        .map(|(index, _)| index);
    let (number, suffix) = match split {
        Some(index) => (&lower[..index], &lower[index..]),
        None => (lower.as_str(), ""),
    };
    let multiplier = if suffix.is_empty() {
        1
    } else {
        multiplier_of(suffix)?
    };
    let is_float = number.contains('.') || number.contains('e');
    if number.is_empty()
        || !number
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '.')
    {
        return None;
    }
    if is_float {
        let mut value: f64 = number.parse().ok()?;
        value *= multiplier as f64;
        return Some(Value::Double(if negative { -value } else { value }));
    }
    if !number.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let value: i128 = number.parse::<i128>().ok()?.checked_mul(multiplier)?;
    let value = if negative { -value } else { value };
    Some(match i32::try_from(value) {
        Ok(v) => Value::Int32(v),
        Err(_) => match i64::try_from(value) {
            Ok(v) => Value::Int64(v),
            Err(_) => Value::Double(value as f64),
        },
    })
}

/// Returns the special floating point value of the text.
fn special_double(text: &str) -> Option<f64> {
    match text.trim().to_ascii_lowercase().as_str() {
        "nan" => Some(f64::NAN),
        "infinity" | "+infinity" => Some(f64::INFINITY),
        "-infinity" => Some(f64::NEG_INFINITY),
        _ => None,
    }
}

/// Compiles the pattern to a regular expression.
fn regex(pattern: &str) -> Option<fancy_regex::Regex> {
    fancy_regex::Regex::new(pattern).ok()
}

/// Parses the date forms the conversion accepts: ISO 8601 and the invariant
/// `MM/dd/yyyy` with an optional time.
pub(crate) fn parse_datetime_text(text: &str) -> Option<PsDateTime> {
    let trimmed = text.trim();
    let iso = regex(
        r"^(\d{4})-(\d{1,2})-(\d{1,2})(?:[T ](\d{1,2}):(\d{2})(?::(\d{2})(?:\.(\d{1,7}))?)?)?\s*(Z|[+-]\d{2}:?\d{2})?$",
    )?;
    if let Ok(Some(caps)) = iso.captures(trimmed) {
        let num = |index: usize| -> u32 {
            caps.get(index)
                .and_then(|m| m.as_str().parse::<u32>().ok())
                .unwrap_or(0)
        };
        let fraction = caps.get(7).map_or(0, |m| {
            let mut digits = m.as_str().to_owned();
            while digits.len() < 7 {
                digits.push('0');
            }
            digits.parse::<u32>().unwrap_or(0)
        });
        let year = caps.get(1)?.as_str().parse::<i32>().ok()?;
        let mut ticks =
            numfmt::ticks_from_civil(year, num(2), num(3), num(4), num(5), num(6), fraction)?;
        let mut kind = DateTimeKind::Unspecified;
        if let Some(zone) = caps.get(8) {
            let zone = zone.as_str();
            if zone == "Z" {
                kind = DateTimeKind::Utc;
            } else {
                let sign: i64 = if zone.starts_with('-') { -1 } else { 1 };
                let digits: String = zone.chars().filter(char::is_ascii_digit).collect();
                let hours: i64 = digits[..2].parse().unwrap_or(0);
                let minutes: i64 = digits[2..].parse().unwrap_or(0);
                ticks -= sign * (hours * 3600 + minutes * 60) * crate::value::TICKS_PER_SECOND;
                kind = DateTimeKind::Local;
            }
        }
        return Some(PsDateTime::new(ticks, kind));
    }
    let us = regex(
        r"^(\d{1,2})/(\d{1,2})/(\d{4})(?:\s+(\d{1,2}):(\d{2})(?::(\d{2}))?(?:\s*([AaPp][Mm]))?)?$",
    )?;
    if let Ok(Some(caps)) = us.captures(trimmed) {
        let num = |index: usize| -> u32 {
            caps.get(index)
                .and_then(|m| m.as_str().parse::<u32>().ok())
                .unwrap_or(0)
        };
        let mut hour = num(4);
        if let Some(meridian) = caps.get(7) {
            let pm = meridian.as_str().eq_ignore_ascii_case("pm");
            hour %= 12;
            if pm {
                hour += 12;
            }
        }
        let year = caps.get(3)?.as_str().parse::<i32>().ok()?;
        let ticks = numfmt::ticks_from_civil(year, num(1), num(2), hour, num(5), num(6), 0)?;
        return Some(PsDateTime::new(ticks, DateTimeKind::Unspecified));
    }
    None
}

/// Parses the time span forms `[-][d.]hh:mm[:ss[.fffffff]]` and `d`.
pub(crate) fn parse_timespan_text(text: &str) -> Option<PsTimeSpan> {
    let trimmed = text.trim();
    let (negative, body) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed),
    };
    if body.is_empty() {
        return None;
    }
    let per_day = numfmt::TICKS_PER_DAY;
    let per_second = crate::value::TICKS_PER_SECOND;
    let ticks: i64 = if body.contains(':') {
        let (day_part, clock) = match body.split_once('.') {
            Some((days, rest)) if rest.contains(':') && !days.contains(':') => {
                (days.parse::<i64>().ok()?, rest)
            }
            _ => (0, body),
        };
        let parts: Vec<&str> = clock.split(':').collect();
        let (hours_text, minutes_text, seconds_text) = match parts.as_slice() {
            [hours, minutes] => (*hours, *minutes, None),
            [hours, minutes, seconds] => (*hours, *minutes, Some(*seconds)),
            _ => return None,
        };
        let hours = hours_text.parse::<i64>().ok()?;
        let minutes = minutes_text.parse::<i64>().ok()?;
        let mut seconds_ticks = 0i64;
        if let Some(seconds_text) = seconds_text {
            let (whole, fraction) = match seconds_text.split_once('.') {
                Some((whole, fraction)) => (whole, fraction),
                None => (seconds_text, ""),
            };
            seconds_ticks = whole.parse::<i64>().ok()? * per_second;
            if !fraction.is_empty() {
                let mut digits = fraction.to_owned();
                while digits.len() < 7 {
                    digits.push('0');
                }
                seconds_ticks += digits[..7].parse::<i64>().ok()?;
            }
        }
        day_part * per_day + hours * 3600 * per_second + minutes * 60 * per_second + seconds_ticks
    } else {
        body.parse::<i64>().ok()? * per_day
    };
    Some(PsTimeSpan::from_ticks(if negative {
        -ticks
    } else {
        ticks
    }))
}

/// The error of a failed cast.
pub(crate) fn cast_error(value_text: &str, to_type: &str, detail: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.PSInvalidCastException",
        format!("Cannot convert value \"{value_text}\" to type \"{to_type}\". Error: \"{detail}\""),
    )
    .with_id("InvalidCastFromStringToInteger")
    .with_category(ErrorCategory::InvalidArgument)
}

/// Builds the error for the type that was not found.
fn type_not_found(name: &str) -> RuntimeError {
    let looks_like_dotnet = name.starts_with("System.")
        || name.starts_with("Microsoft.")
        || name.starts_with("Windows.");
    if looks_like_dotnet {
        return RuntimeError::dotnet_unavailable(name);
    }
    RuntimeError::runtime(format!("Unable to find type [{name}]."))
        .with_id("TypeNotFound")
        .with_category(ErrorCategory::InvalidOperation)
}

/// A simple type name for [`Interp::resolve_type`].
pub(crate) fn simple_type_name(name: &str) -> TypeName {
    TypeName::Simple {
        span: Span::default(),
        name: name.to_owned(),
        assembly: None,
    }
}

/// Parses a type name written as text (`string[]`, `System.IO.FileInfo`,
/// `System.Collections.Generic.List[string]`).
pub(crate) fn parse_type_name_text(text: &str) -> TypeName {
    let text = text.trim();
    if let Some(inner) = text.strip_suffix("[]") {
        return TypeName::Array {
            span: Span::default(),
            element: Box::new(parse_type_name_text(inner)),
            rank: 1,
        };
    }
    if let (Some(open), true) = (text.find('['), text.ends_with(']')) {
        let base = &text[..open];
        let inner = &text[open + 1..text.len() - 1];
        let mut arguments = Vec::new();
        let mut depth = 0;
        let mut current = String::new();
        for c in inner.chars() {
            match c {
                '[' => {
                    depth += 1;
                    current.push(c);
                }
                ']' => {
                    depth -= 1;
                    current.push(c);
                }
                ',' if depth == 0 => {
                    arguments.push(parse_type_name_text(&current));
                    current.clear();
                }
                _ => current.push(c),
            }
        }
        if !current.trim().is_empty() {
            arguments.push(parse_type_name_text(&current));
        }
        return TypeName::Generic {
            span: Span::default(),
            base: Box::new(simple_type_name(base)),
            arguments,
        };
    }
    simple_type_name(text)
}

impl Interp {
    /// The type `name` resolves to, as a cast resolves it.
    pub(crate) fn resolve_type(&mut self, name: &TypeName) -> Result<TypeRef, RuntimeError> {
        match name {
            TypeName::Simple { name, .. } => {
                let namespaces = self.namespaces.clone();
                match self.shared.types.resolve(name, &[], &namespaces) {
                    Some(found) => Ok(found),
                    None => Err(type_not_found(name)),
                }
            }
            TypeName::Generic {
                base, arguments, ..
            } => {
                let mut resolved = Vec::new();
                for argument in arguments {
                    resolved.push(self.resolve_type(argument)?);
                }
                let base_name = base.full_name();
                let namespaces = self.namespaces.clone();
                match self
                    .shared
                    .types
                    .resolve(&base_name, &resolved, &namespaces)
                {
                    Some(found) => Ok(found),
                    None => Err(type_not_found(&name.full_name())),
                }
            }
            TypeName::Array { element, rank, .. } => {
                let element = self.resolve_type(element)?;
                Ok(array_type_of(element, *rank))
            }
        }
    }

    /// The type named by text.
    pub(crate) fn resolve_type_text(&mut self, text: &str) -> Result<TypeRef, RuntimeError> {
        let name = parse_type_name_text(text);
        self.resolve_type(&name)
    }

    /// The type of a value, as `GetType()` reports it.
    pub(crate) fn type_of(&self, value: &Value) -> Option<TypeRef> {
        match value {
            Value::Null | Value::AutomationNull => None,
            Value::Instance(instance) => Some(instance.ps_type()),
            Value::Enum(e) => Some(e.enum_type.clone()),
            Value::Array(array) => match &array.element_type {
                Some(element) => Some(array_type_of(element.clone(), 1)),
                None => self.resolve_full("System.Object[]"),
            },
            Value::Object(object) => match object.base_value() {
                Some(base) => self.type_of(&base),
                None => self.resolve_full("System.Management.Automation.PSCustomObject"),
            },
            other => {
                let name = other.type_name()?;
                self.resolve_full(&name)
            }
        }
    }

    /// The type with the full name `name`, arrays included.
    pub(crate) fn resolve_full(&self, name: &str) -> Option<TypeRef> {
        if let Some(element) = name.strip_suffix("[]") {
            let element = self.resolve_full(element)?;
            return Some(array_type_of(element, 1));
        }
        self.shared.types.resolve(name, &[], &[])
    }

    /// The elements of a value that is enumerated in the pipeline; `None`
    /// for scalars, strings and dictionaries.
    pub(crate) fn enumerate_value(&mut self, value: &Value) -> Option<Vec<Value>> {
        match value {
            Value::Array(array) => Some(array.to_vec()),
            Value::Instance(instance) => {
                let instance = instance.clone();
                instance.enumerate(self)
            }
            Value::Object(object) => match object.base_value() {
                Some(base) => self.enumerate_value(&base),
                None => None,
            },
            _ => None,
        }
    }

    /// The text of a value: `[string]$value`.
    pub(crate) fn text_of(&mut self, value: &Value) -> String {
        match value {
            Value::Null | Value::AutomationNull => String::new(),
            Value::Bool(v) | Value::Switch(v) => if *v { "True" } else { "False" }.to_owned(),
            Value::SByte(v) => v.to_string(),
            Value::Byte(v) => v.to_string(),
            Value::Int16(v) => v.to_string(),
            Value::UInt16(v) => v.to_string(),
            Value::Int32(v) => v.to_string(),
            Value::UInt32(v) => v.to_string(),
            Value::Int64(v) => v.to_string(),
            Value::UInt64(v) => v.to_string(),
            Value::Single(v) => numfmt::single_to_string(*v),
            Value::Double(v) => numfmt::double_to_string(*v),
            Value::Decimal(v) => v.to_string(),
            Value::BigInt(v) => v.to_string(),
            Value::Char(v) => char::from_u32(u32::from(*v))
                .unwrap_or('\u{FFFD}')
                .to_string(),
            Value::String(v) => v.to_string(),
            Value::DateTime(v) => numfmt::datetime_invariant_text(v.ticks),
            Value::TimeSpan(v) => numfmt::timespan_text(v.ticks),
            Value::Enum(e) => self.enum_text(e),
            Value::Array(array) => {
                let items = array.to_vec();
                let separator = match self.lookup_var("OFS") {
                    Some(Value::Null) | Some(Value::AutomationNull) => String::new(),
                    Some(other) => self.text_of(&other),
                    None => " ".to_owned(),
                };
                let mut parts = Vec::with_capacity(items.len());
                for item in &items {
                    parts.push(self.text_of(item));
                }
                parts.join(&separator)
            }
            Value::Hashtable(table) => {
                if table.is_ordered() {
                    "System.Collections.Specialized.OrderedDictionary".to_owned()
                } else {
                    "System.Collections.Hashtable".to_owned()
                }
            }
            Value::Object(object) => match object.base_value() {
                Some(base) => self.text_of(&base),
                None => {
                    let mut parts = Vec::new();
                    for (name, member_value) in object.note_properties() {
                        let text = self.text_of(&member_value);
                        parts.push(format!("{name}={text}"));
                    }
                    format!("@{{{}}}", parts.join("; "))
                }
            },
            Value::Instance(instance) => {
                let instance = instance.clone();
                instance.to_text(self)
            }
            Value::ScriptBlock(block) => script_block_text(block),
            Value::Type(ty) => ty.full_name().to_owned(),
            Value::Reference(_) => "System.Management.Automation.PSReference".to_owned(),
        }
    }

    /// The text of an enum value: the name, or the names joined with a comma
    /// for flags.
    pub(crate) fn enum_text(&self, value: &EnumValue) -> String {
        let Some(names) = value.enum_type.enum_values() else {
            return value.value.to_string();
        };
        if let Some((name, _)) = names.iter().find(|(_, number)| *number == value.value) {
            return name.clone();
        }
        if value.enum_type.is_flags() && value.value != 0 {
            let mut remaining = value.value;
            let mut parts = Vec::new();
            for (name, number) in &names {
                if *number != 0 && remaining & *number == *number {
                    parts.push(name.clone());
                    remaining &= !*number;
                }
            }
            if remaining == 0 && !parts.is_empty() {
                return parts.join(", ");
            }
        }
        value.value.to_string()
    }

    /// The truth of a value: `[bool]$value`.
    pub(crate) fn truth(&mut self, value: &Value) -> bool {
        match value {
            Value::Null | Value::AutomationNull => false,
            Value::Bool(v) | Value::Switch(v) => *v,
            Value::String(text) => !text.is_empty(),
            Value::Char(c) => *c != 0,
            Value::Single(v) => *v != 0.0,
            Value::Double(v) => *v != 0.0,
            Value::Decimal(v) => !v.is_zero(),
            Value::BigInt(v) => v.to_string() != "0",
            Value::Array(array) => {
                let items = array.to_vec();
                match items.as_slice() {
                    [] => false,
                    [only] => self.truth_scalar(only),
                    _ => true,
                }
            }
            Value::Object(object) => match object.base_value() {
                Some(base) => self.truth(&base),
                None => true,
            },
            Value::Instance(instance) => {
                let instance = instance.clone();
                match instance.enumerate(self) {
                    Some(items) => match items.as_slice() {
                        [] => false,
                        [only] => self.truth_scalar(only),
                        _ => true,
                    },
                    None => true,
                }
            }
            Value::Enum(e) => e.value != 0,
            other => match int_of(other) {
                Some(number) => number != 0,
                None => true,
            },
        }
    }

    /// Returns whether the scalar value is true.
    fn truth_scalar(&mut self, value: &Value) -> bool {
        match value {
            Value::Array(_) => true,
            other => self.truth(other),
        }
    }

    /// Converts a value to a number value of the narrowest fitting type.
    fn number_of(&mut self, value: &Value, target: &str) -> Result<Value, RuntimeError> {
        match value {
            Value::Null | Value::AutomationNull => Ok(Value::Int32(0)),
            Value::Bool(v) | Value::Switch(v) => Ok(Value::Int32(i32::from(*v))),
            Value::Char(c) => Ok(Value::Int32(i32::from(*c))),
            Value::String(text) => {
                if text.trim().is_empty() {
                    return Ok(Value::Int32(0));
                }
                if let Some(number) = parse_number_text(text) {
                    return Ok(number);
                }
                if let Some(special) = special_double(text) {
                    return Ok(Value::Double(special));
                }
                Err(cast_error(
                    text,
                    target,
                    &format!("The input string '{text}' was not in a correct format."),
                ))
            }
            Value::Enum(e) => match i64::try_from(e.value) {
                Ok(number) => Ok(Value::Int64(number)),
                Err(_) => Ok(Value::Double(e.value as f64)),
            },
            Value::Array(array) if array.len() == 1 => {
                let first = array.to_vec().remove(0);
                self.number_of(&first, target)
            }
            Value::Object(object) if object.base_value().is_some() => match object.base_value() {
                Some(base) => self.number_of(&base, target),
                None => Err(RuntimeError::invalid_cast("", "", target)),
            },
            other if other.is_numeric() => Ok(other.clone()),
            other => {
                let from = other.type_name().unwrap_or_default();
                let text = self.text_of(other);
                Err(RuntimeError::invalid_cast(&text, &from, target))
            }
        }
    }

    /// Converts a value to a primitive type.
    pub(crate) fn convert_prim(
        &mut self,
        value: &Value,
        prim: Prim,
    ) -> Result<Value, RuntimeError> {
        let target = prim.full_name();
        match prim {
            Prim::Object => Ok(value.clone()),
            Prim::Void => Ok(Value::AutomationNull),
            Prim::Str => Ok(Value::String(Arc::from(self.text_of(value)))),
            Prim::Bool => Ok(Value::Bool(self.truth(value))),
            Prim::Switch => Ok(Value::Switch(self.truth(value))),
            Prim::Char => match value {
                Value::Char(_) => Ok(value.clone()),
                Value::String(text) => {
                    let mut chars = text.chars();
                    match (chars.next(), chars.next()) {
                        (Some(c), None) if (c as u32) < 0x10000 => Ok(Value::Char(c as u16)),
                        _ => Err(cast_error(
                            text,
                            target,
                            "String must be exactly one character long.",
                        )),
                    }
                }
                other => {
                    let number = self.number_of(other, target)?;
                    match int_of(&number) {
                        Some(n) if (0..=0xFFFF).contains(&n) => {
                            Ok(Value::Char(num_traits::AsPrimitive::<u16>::as_(n)))
                        }
                        _ => {
                            let text = self.text_of(other);
                            Err(cast_error(
                                &text,
                                target,
                                "Value was either too large or too small for a character.",
                            ))
                        }
                    }
                }
            },
            Prim::DateTime => match value {
                Value::DateTime(_) => Ok(value.clone()),
                Value::String(text) => match parse_datetime_text(text) {
                    Some(date) => Ok(Value::DateTime(date)),
                    None => Err(cast_error(
                        text,
                        target,
                        &format!("String '{text}' was not recognized as a valid DateTime."),
                    )),
                },
                Value::Object(object) if object.base_value().is_some() => match object.base_value()
                {
                    Some(base) => self.convert_prim(&base, prim),
                    None => Err(RuntimeError::invalid_cast("", "", target)),
                },
                other => {
                    let from = other.type_name().unwrap_or_else(|| "null".to_owned());
                    let text = self.text_of(other);
                    Err(RuntimeError::invalid_cast(&text, &from, target))
                }
            },
            Prim::TimeSpan => match value {
                Value::TimeSpan(_) => Ok(value.clone()),
                Value::String(text) => match parse_timespan_text(text) {
                    Some(span) => Ok(Value::TimeSpan(span)),
                    None => Err(cast_error(
                        text,
                        target,
                        &format!("String '{text}' was not recognized as a valid TimeSpan."),
                    )),
                },
                other => {
                    let from = other.type_name().unwrap_or_else(|| "null".to_owned());
                    let text = self.text_of(other);
                    Err(RuntimeError::invalid_cast(&text, &from, target))
                }
            },
            Prim::BigInt => {
                if let Value::BigInt(_) = value {
                    return Ok(value.clone());
                }
                if let Value::String(text) = value
                    && let Ok(big) = BigInt::from_str(text.trim())
                {
                    return Ok(Value::BigInt(Arc::new(big)));
                }
                let number = self.number_of(value, target)?;
                match &number {
                    Value::BigInt(_) => Ok(number),
                    other => match int_of(other) {
                        Some(n) => Ok(Value::BigInt(Arc::new(BigInt::from(n)))),
                        None => {
                            let f = float_of(other).unwrap_or(0.0).round_ties_even();
                            match BigInt::from_str(&format!("{f:.0}")) {
                                Ok(big) => Ok(Value::BigInt(Arc::new(big))),
                                Err(_) => Err(cast_error(
                                    &self.text_of(value),
                                    target,
                                    "Value was either too large or too small.",
                                )),
                            }
                        }
                    },
                }
            }
            Prim::Decimal => {
                let number = self.number_of(value, target)?;
                match &number {
                    Value::Decimal(_) => Ok(number),
                    Value::String(_) => Ok(number),
                    other => {
                        if let Value::String(text) = value
                            && let Ok(d) = Decimal::from_str(text.trim())
                        {
                            return Ok(Value::Decimal(d));
                        }
                        if let Some(n) = int_of(other) {
                            return Decimal::from_str(&n.to_string())
                                .map(Value::Decimal)
                                .map_err(|_| {
                                    cast_error(
                                        &n.to_string(),
                                        target,
                                        Prim::Decimal.overflow_text(),
                                    )
                                });
                        }
                        match Decimal::try_from(float_of(other).unwrap_or(0.0)) {
                            Ok(d) => Ok(Value::Decimal(d)),
                            Err(_) => Err(cast_error(
                                &self.text_of(value),
                                target,
                                Prim::Decimal.overflow_text(),
                            )),
                        }
                    }
                }
            }
            Prim::Single | Prim::Double => {
                if prim == Prim::Double
                    && let Value::Double(_) = value
                {
                    return Ok(value.clone());
                }
                let number = self.number_of(value, target)?;
                let f = float_of(&number).unwrap_or(0.0);
                Ok(if prim == Prim::Double {
                    Value::Double(f)
                } else {
                    Value::Single(num_traits::AsPrimitive::<f32>::as_(f))
                })
            }
            _ => {
                let Some((low, high)) = prim.range() else {
                    return Err(RuntimeError::invalid_cast("", "", target));
                };
                let number = self.number_of(value, target)?;
                let integer = match int_of(&number) {
                    Some(n) => Some(n),
                    None => match &number {
                        Value::BigInt(big) => big.to_string().parse::<i128>().ok(),
                        Value::Decimal(d) => d
                            .round_dp_with_strategy(
                                0,
                                rust_decimal::RoundingStrategy::MidpointNearestEven,
                            )
                            .to_string()
                            .parse::<i128>()
                            .ok(),
                        other => float_of(other).and_then(round_to_i128),
                    },
                };
                match integer {
                    Some(n) if n >= low && n <= high => Ok(prim.make_int(n)),
                    _ => {
                        let text = self.text_of(value);
                        Err(cast_error(&text, target, prim.overflow_text()))
                    }
                }
            }
        }
    }

    /// Converts `value` to `target` with the PowerShell conversion rules.
    pub(crate) fn convert_value(
        &mut self,
        value: &Value,
        target: &TypeRef,
    ) -> Result<Value, RuntimeError> {
        let name = target.full_name().to_owned();
        if let Some(prim) = prim_of(&name) {
            return self.convert_prim(value, prim);
        }
        if let Some(element) = target.element_type() {
            return self.convert_to_array(value, &element);
        }
        match name.as_str() {
            "System.Management.Automation.PSObject" => {
                return Ok(match value {
                    Value::Object(_) => value.clone(),
                    Value::Null | Value::AutomationNull => {
                        Value::Object(Arc::new(PsObject::custom()))
                    }
                    other => Value::Object(Arc::new(PsObject::wrap(
                        other.clone(),
                        other.type_name().into_iter().collect(),
                    ))),
                });
            }
            "System.Management.Automation.PSCustomObject" => return self.to_custom_object(value),
            "System.Collections.Hashtable" | "System.Collections.Specialized.OrderedDictionary" => {
                return self.to_hashtable(value, name.ends_with("OrderedDictionary"));
            }
            "System.Management.Automation.ScriptBlock" => {
                return match value {
                    Value::ScriptBlock(_) => Ok(value.clone()),
                    other => {
                        let text = self.text_of(other);
                        self.script_block_from_text(&text)
                    }
                };
            }
            "System.Type" | "System.RuntimeType" => {
                return match value {
                    Value::Type(_) => Ok(value.clone()),
                    other => {
                        let text = self.text_of(other);
                        let ty = self.resolve_type_text(&text)?;
                        Ok(Value::Type(ty))
                    }
                };
            }
            "System.Array" => {
                return match value {
                    Value::Array(_) => Ok(value.clone()),
                    other => Ok(Value::array(vec![other.clone()])),
                };
            }
            "System.Management.Automation.PSReference" => {
                if let Value::Reference(_) = value {
                    return Ok(value.clone());
                }
            }
            _ => {}
        }
        if target.kind() == TypeKind::Enum {
            return self.to_enum(value, target);
        }
        if let Some(converted) = target.convert_from(value, self)? {
            return Ok(converted);
        }
        if target.is_instance(value) && !value.is_null() {
            return Ok(value.clone());
        }
        if let Value::Object(object) = value
            && let Some(base) = object.base_value()
            && target.is_instance(&base)
        {
            return Ok(base);
        }
        match value {
            Value::Hashtable(table) if target.kind() == TypeKind::Class => {
                let created = target.construct(&[], self)?;
                for (key, entry) in table.entries() {
                    let key_text = self.text_of(&key);
                    self.set_member_value(&created, &key_text, entry)?;
                }
                return Ok(created);
            }
            Value::Object(object) if object.base_value().is_none() => {
                if target.kind() == TypeKind::Class {
                    let created = target.construct(&[], self)?;
                    for (key, entry) in object.note_properties() {
                        self.set_member_value(&created, &key, entry)?;
                    }
                    return Ok(created);
                }
            }
            Value::Null | Value::AutomationNull
                if (target.kind() == TypeKind::Class || target.kind() == TypeKind::Interface) =>
            {
                return Ok(Value::Null);
            }
            _ => {}
        }
        if !value.is_null()
            && let Ok(created) = target.construct(std::slice::from_ref(value), self)
        {
            return Ok(created);
        }
        let from = value.type_name().unwrap_or_else(|| "null".to_owned());
        let text = self.text_of(value);
        Err(RuntimeError::invalid_cast(&text, &from, &name))
    }

    /// Converts the value to an array of the element type.
    fn convert_to_array(
        &mut self,
        value: &Value,
        element: &TypeRef,
    ) -> Result<Value, RuntimeError> {
        if value.is_null() {
            return Ok(Value::Null);
        }
        let items = match value {
            Value::String(text) if element.full_name() == "System.Char" => text
                .chars()
                .map(|c| Value::Char(num_traits::AsPrimitive::<u16>::as_(c as u32)))
                .collect::<Vec<_>>(),
            other => match self.enumerate_value(other) {
                Some(items) => items,
                None => vec![other.clone()],
            },
        };
        let mut converted = Vec::with_capacity(items.len());
        for item in &items {
            converted.push(self.convert_value(item, element)?);
        }
        if element.full_name() == "System.Object" {
            return Ok(Value::Array(PsArray::new(converted)));
        }
        Ok(Value::Array(PsArray::typed(converted, element.clone())))
    }

    /// Converts the value to a custom object.
    pub(crate) fn to_custom_object(&mut self, value: &Value) -> Result<Value, RuntimeError> {
        match value {
            Value::Hashtable(table) => {
                let object = PsObject::custom();
                for (key, entry) in table.entries() {
                    let name = self.text_of(&key);
                    object.set_note(&name, entry);
                }
                Ok(Value::Object(Arc::new(object)))
            }
            Value::Object(object) if object.is_custom() => Ok(value.clone()),
            Value::Null | Value::AutomationNull => Ok(Value::Object(Arc::new(PsObject::custom()))),
            other => {
                let from = other.type_name().unwrap_or_default();
                let text = self.text_of(other);
                Err(RuntimeError::invalid_cast(
                    &text,
                    &from,
                    "System.Management.Automation.PSCustomObject",
                ))
            }
        }
    }

    /// Converts the value to a hashtable.
    fn to_hashtable(&mut self, value: &Value, ordered: bool) -> Result<Value, RuntimeError> {
        match value {
            Value::Hashtable(table) => {
                if table.is_ordered() == ordered {
                    return Ok(value.clone());
                }
                let copy = PsHashtable::new(ordered);
                for (key, entry) in table.entries() {
                    copy.insert(key, entry);
                }
                Ok(Value::Hashtable(copy))
            }
            Value::Instance(instance) => match instance.dictionary_entries() {
                Some(entries) => {
                    let copy = PsHashtable::new(ordered);
                    for (key, entry) in entries {
                        copy.insert(key, entry);
                    }
                    Ok(Value::Hashtable(copy))
                }
                None => {
                    let text = self.text_of(value);
                    Err(RuntimeError::invalid_cast(
                        &text,
                        &value.type_name().unwrap_or_default(),
                        "System.Collections.Hashtable",
                    ))
                }
            },
            other => {
                let text = self.text_of(other);
                Err(RuntimeError::invalid_cast(
                    &text,
                    &other.type_name().unwrap_or_default(),
                    "System.Collections.Hashtable",
                ))
            }
        }
    }

    /// Converts the value to the enumeration.
    fn to_enum(&mut self, value: &Value, target: &TypeRef) -> Result<Value, RuntimeError> {
        let values = target.enum_values().unwrap_or_default();
        let name = target.full_name().to_owned();
        match value {
            Value::Enum(e) if e.enum_type.full_name() == name => Ok(value.clone()),
            Value::String(text) => {
                let mut total: i128 = 0;
                for part in text.split(',') {
                    let part = part.trim();
                    if part.is_empty() {
                        continue;
                    }
                    let folded = fold_case(part);
                    if let Some((_, number)) =
                        values.iter().find(|(entry, _)| fold_case(entry) == folded)
                    {
                        total |= *number;
                    } else if let Ok(number) = part.parse::<i128>() {
                        total |= number;
                    } else {
                        let allowed: Vec<String> =
                            values.iter().map(|(entry, _)| entry.clone()).collect();
                        return Err(cast_error(
                            text,
                            &name,
                            &format!(
                                "Unable to match the identifier name {part} to a valid enumerator name. Specify one of the following enumerator names and try again: {}",
                                allowed.join(", ")
                            ),
                        ));
                    }
                }
                Ok(Value::Enum(EnumValue {
                    enum_type: target.clone(),
                    value: total,
                }))
            }
            other => {
                let number = self.number_of(other, &name)?;
                match int_of(&number) {
                    Some(n) => {
                        if !target.is_flags() && !values.iter().any(|(_, entry)| *entry == n) {
                            let text = self.text_of(other);
                            return Err(cast_error(
                                &text,
                                &name,
                                &format!(
                                    "The value {text} is not a valid value for the {} enumeration.",
                                    name.rsplit('.').next().unwrap_or(&name)
                                ),
                            ));
                        }
                        Ok(Value::Enum(EnumValue {
                            enum_type: target.clone(),
                            value: n,
                        }))
                    }
                    None => {
                        let text = self.text_of(other);
                        Err(RuntimeError::invalid_cast(
                            &text,
                            &other.type_name().unwrap_or_default(),
                            &name,
                        ))
                    }
                }
            }
        }
    }

    /// Creates a script block value from text.
    pub(crate) fn script_block_from_text(&mut self, text: &str) -> Result<Value, RuntimeError> {
        let parsed = crate::parse::parse_text(text)?;
        Ok(Value::ScriptBlock(Arc::new(ScriptBlockValue {
            ast: parsed.ast.clone(),
            source: parsed.source.clone(),
            file: None,
            session_state: None,
            is_filter: false,
            captured: None,
        })))
    }
}

/// The text inside the braces of a script block.
pub(crate) fn script_block_text(block: &ScriptBlockValue) -> String {
    let span = block.ast.span;
    let text = span.text(&block.source);
    if text.starts_with('{') && text.ends_with('}') && text.len() >= 2 {
        text[1..text.len() - 1].to_owned()
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Prim, int_of, parse_datetime_text, parse_number_text, parse_timespan_text, prim_of,
    };
    use crate::value::Value;

    /// Covers the case: number text forms.
    #[test]
    fn number_text_forms() {
        assert_eq!(parse_number_text("42"), Some(Value::Int32(42)));
        assert_eq!(parse_number_text(" -7 "), Some(Value::Int32(-7)));
        assert_eq!(parse_number_text("0x1F"), Some(Value::Int32(31)));
        assert_eq!(parse_number_text("0xFFFFFFFF"), Some(Value::Int32(-1)));
        assert_eq!(parse_number_text("0b101"), Some(Value::Int32(5)));
        assert_eq!(parse_number_text("1kb"), Some(Value::Int32(1024)));
        assert_eq!(parse_number_text("2gb"), Some(Value::Int64(2_147_483_648)));
        assert_eq!(parse_number_text("1.5"), Some(Value::Double(1.5)));
        assert_eq!(parse_number_text("1e3"), Some(Value::Double(1000.0)));
        assert_eq!(parse_number_text("abc"), None);
        assert_eq!(parse_number_text(""), None);
    }

    /// Covers the case: primitives are found by name.
    #[test]
    fn primitives_are_found_by_name() {
        assert_eq!(prim_of("System.Int32"), Some(Prim::Int32));
        assert_eq!(prim_of("System.IO.File"), None);
        assert_eq!(int_of(&Value::UInt16(7)), Some(7));
        assert_eq!(int_of(&Value::Double(1.0)), None);
    }

    /// Covers the case: dates and spans.
    #[test]
    fn dates_and_spans() {
        let date = parse_datetime_text("2024-01-15T10:30:00Z");
        assert!(date.is_some());
        assert!(parse_datetime_text("12/25/2023").is_some());
        assert!(parse_datetime_text("nonsense").is_none());
        let span = parse_timespan_text("1.02:03:04");
        assert_eq!(
            span.map(|s| s.ticks),
            Some((((26 * 60 + 3) * 60) + 4) * 10_000_000)
        );
        assert_eq!(
            parse_timespan_text("-00:00:01").map(|s| s.ticks),
            Some(-10_000_000)
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
