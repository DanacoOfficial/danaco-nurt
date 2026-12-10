// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::util
// Responsibility:   Argument conversion, error constructors and array helpers shared by the types.
// Dependencies:     nurt-ps-runtime, rust_decimal
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Helpers shared by the emulated types.

use std::path::{Path, PathBuf};

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::{ErrorCategory, RuntimeError};
use nurt_ps_runtime::instance::NetInstance;
use nurt_ps_runtime::value::{EnumValue, PsArray, Value, fold_case};
use rust_decimal::Decimal;
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};

use crate::base::type_ref;

/// The error of a method called with an argument count that matches no
/// overload.
pub(crate) fn no_overload(method: &str, argc: usize) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.MethodException",
        format!("Cannot find an overload for \"{method}\" and the argument count: \"{argc}\"."),
    )
    .with_id("MethodCountCouldNotFindBest")
}

/// The error of a type without a matching constructor.
pub(crate) fn no_ctor(type_name: &str) -> RuntimeError {
    RuntimeError::new(
        "System.Management.Automation.MethodException",
        format!(
            "A constructor was not found. Cannot find an appropriate constructor for type {type_name}."
        ),
    )
    .with_id("CannotFindAppropriateCtor")
}

/// `System.ArgumentNullException`.
pub(crate) fn arg_null(param: &str) -> RuntimeError {
    RuntimeError::new(
        "System.ArgumentNullException",
        format!("Value cannot be null. (Parameter '{param}')"),
    )
    .with_category(ErrorCategory::InvalidArgument)
}

/// `System.ArgumentOutOfRangeException`.
pub(crate) fn arg_range(param: &str) -> RuntimeError {
    RuntimeError::new(
        "System.ArgumentOutOfRangeException",
        format!("Specified argument was out of the range of valid values. (Parameter '{param}')"),
    )
    .with_category(ErrorCategory::InvalidArgument)
}

/// `System.FormatException`.
pub(crate) fn format_error(message: &str) -> RuntimeError {
    RuntimeError::new("System.FormatException", message).with_category(ErrorCategory::InvalidData)
}

/// `System.OverflowException` for the type `target`.
pub(crate) fn overflow(target: &str) -> RuntimeError {
    let article = if target.starts_with(['I', 'O', 'A', 'E']) || target == "SByte" {
        "an"
    } else {
        "a"
    };
    RuntimeError::new(
        "System.OverflowException",
        format!("Value was either too large or too small for {article} {target}."),
    )
    .with_category(ErrorCategory::InvalidData)
}

/// `System.NotSupportedException`.
pub(crate) fn not_supported(message: &str) -> RuntimeError {
    RuntimeError::new("System.NotSupportedException", message)
        .with_category(ErrorCategory::NotImplemented)
}

/// Maps an I/O error to the exception .NET raises for `path`.
pub(crate) fn io_error(error: &std::io::Error, path: &str, directory: bool) -> RuntimeError {
    use std::io::ErrorKind;
    match error.kind() {
        ErrorKind::NotFound if directory => RuntimeError::new(
            "System.IO.DirectoryNotFoundException",
            format!("Could not find a part of the path '{path}'."),
        )
        .with_category(ErrorCategory::ObjectNotFound),
        ErrorKind::NotFound => RuntimeError::new(
            "System.IO.FileNotFoundException",
            format!("Could not find file '{path}'."),
        )
        .with_category(ErrorCategory::ObjectNotFound),
        ErrorKind::PermissionDenied => RuntimeError::new(
            "System.UnauthorizedAccessException",
            format!("Access to the path '{path}' is denied."),
        )
        .with_category(ErrorCategory::PermissionDenied),
        ErrorKind::AlreadyExists => RuntimeError::new(
            "System.IO.IOException",
            format!("The file '{path}' already exists."),
        )
        .with_category(ErrorCategory::ResourceExists),
        _ => RuntimeError::new("System.IO.IOException", format!("{error} : '{path}'"))
            .with_category(ErrorCategory::WriteError),
    }
}

/// The text of an argument; `$null` is the empty string.
pub(crate) fn text_arg(cx: &mut dyn CallContext, value: &Value) -> String {
    match value {
        Value::String(text) => text.to_string(),
        Value::Null | Value::AutomationNull => String::new(),
        Value::Char(unit) => String::from_utf16_lossy(&[*unit]),
        other => cx.to_text(other),
    }
}

/// Whether the argument is `$null`.
pub(crate) fn is_null(value: &Value) -> bool {
    value.is_null()
}

/// Converts the number into a 64-bit integer.
fn f64_to_i64(number: f64) -> Result<i64, RuntimeError> {
    let rounded = number.round_ties_even();
    if rounded.is_finite()
        && (-9.223_372_036_854_776e18..9.223_372_036_854_776e18).contains(&rounded)
    {
        Ok(num_traits::AsPrimitive::<i64>::as_(rounded))
    } else {
        Err(overflow("Int64"))
    }
}

/// The integer value of a number-like argument without invoking the
/// runtime; `None` for other values.
pub(crate) fn plain_i128(value: &Value) -> Option<i128> {
    match value {
        Value::SByte(n) => Some(i128::from(*n)),
        Value::Byte(n) => Some(i128::from(*n)),
        Value::Int16(n) => Some(i128::from(*n)),
        Value::UInt16(n) => Some(i128::from(*n)),
        Value::Int32(n) => Some(i128::from(*n)),
        Value::UInt32(n) => Some(i128::from(*n)),
        Value::Int64(n) => Some(i128::from(*n)),
        Value::UInt64(n) => Some(i128::from(*n)),
        Value::Char(n) => Some(i128::from(*n)),
        Value::Bool(b) => Some(i128::from(*b)),
        Value::Enum(e) => Some(e.value),
        _ => None,
    }
}

/// An argument as `long`, with the conversions of a method call.
pub(crate) fn to_i64(cx: &mut dyn CallContext, value: &Value) -> Result<i64, RuntimeError> {
    if let Some(n) = plain_i128(value) {
        return i64::try_from(n).map_err(|_| overflow("Int64"));
    }
    match value {
        Value::Double(d) => f64_to_i64(*d),
        Value::Single(d) => f64_to_i64(f64::from(*d)),
        Value::Decimal(d) => f64_to_i64(d.to_f64().unwrap_or(f64::NAN)),
        _ => match cx.convert_to(value, "System.Int64")? {
            Value::Int64(n) => Ok(n),
            _ => Err(RuntimeError::invalid_cast(
                &cx.to_text(value),
                &value.type_name().unwrap_or_default(),
                "System.Int64",
            )),
        },
    }
}

/// An argument as `int`.
pub(crate) fn to_i32(cx: &mut dyn CallContext, value: &Value) -> Result<i32, RuntimeError> {
    let wide = to_i64(cx, value)?;
    i32::try_from(wide).map_err(|_| overflow("Int32"))
}

/// An argument as a non-negative index or count.
pub(crate) fn to_usize(
    cx: &mut dyn CallContext,
    value: &Value,
    param: &str,
) -> Result<usize, RuntimeError> {
    let wide = to_i64(cx, value)?;
    usize::try_from(wide).map_err(|_| arg_range(param))
}

/// An argument as `double`.
pub(crate) fn to_f64(cx: &mut dyn CallContext, value: &Value) -> Result<f64, RuntimeError> {
    match value {
        Value::Double(d) => Ok(*d),
        Value::Single(d) => Ok(f64::from(*d)),
        Value::Decimal(d) => Ok(d.to_f64().unwrap_or(f64::NAN)),
        Value::BigInt(b) => Ok(b.to_string().parse::<f64>().unwrap_or(f64::NAN)),
        other => {
            if let Some(n) = plain_i128(other) {
                return Ok(n as f64);
            }
            match cx.convert_to(other, "System.Double")? {
                Value::Double(d) => Ok(d),
                _ => Err(RuntimeError::invalid_cast(
                    &cx.to_text(other),
                    &other.type_name().unwrap_or_default(),
                    "System.Double",
                )),
            }
        }
    }
}

/// An argument as `decimal`.
pub(crate) fn to_decimal(cx: &mut dyn CallContext, value: &Value) -> Result<Decimal, RuntimeError> {
    match value {
        Value::Decimal(d) => Ok(*d),
        Value::Double(d) => Decimal::from_f64(*d).ok_or_else(|| overflow("Decimal")),
        Value::Single(d) => Decimal::from_f64(f64::from(*d)).ok_or_else(|| overflow("Decimal")),
        other => {
            if let Some(n) = plain_i128(other) {
                return Decimal::from_i128(n).ok_or_else(|| overflow("Decimal"));
            }
            match cx.convert_to(other, "System.Decimal")? {
                Value::Decimal(d) => Ok(d),
                _ => Err(overflow("Decimal")),
            }
        }
    }
}

/// An argument as `bool`.
pub(crate) fn to_bool(cx: &mut dyn CallContext, value: &Value) -> bool {
    match value {
        Value::Bool(b) | Value::Switch(b) => *b,
        other => cx.to_bool(other),
    }
}

/// An argument as a UTF-16 code unit.
pub(crate) fn to_char(cx: &mut dyn CallContext, value: &Value) -> Result<u16, RuntimeError> {
    match value {
        Value::Char(c) => Ok(*c),
        Value::String(s) => {
            let units: Vec<u16> = s.encode_utf16().collect();
            if let [unit] = units.as_slice() {
                Ok(*unit)
            } else {
                Err(RuntimeError::invalid_cast(
                    s,
                    "System.String",
                    "System.Char",
                ))
            }
        }
        other => {
            let n = to_i64(cx, other)?;
            u16::try_from(n).map_err(|_| overflow("Char"))
        }
    }
}

/// The bytes of a `byte[]` argument.
pub(crate) fn to_bytes(cx: &mut dyn CallContext, value: &Value) -> Result<Vec<u8>, RuntimeError> {
    match value {
        Value::Array(array) => {
            let items = array.to_vec();
            let mut out = Vec::with_capacity(items.len());
            for item in &items {
                let n = to_i64(cx, item)?;
                out.push(u8::try_from(n).map_err(|_| overflow("Byte"))?);
            }
            Ok(out)
        }
        Value::Null | Value::AutomationNull => Err(arg_null("bytes")),
        other => {
            let n = to_i64(cx, other)?;
            Ok(vec![u8::try_from(n).map_err(|_| overflow("Byte"))?])
        }
    }
}

/// UTF-16 code units of a string, the unit of .NET indexes and lengths.
pub(crate) fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// A string from UTF-16 code units; unpaired surrogates become U+FFFD.
pub(crate) fn from_u16(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

/// A typed array of `elem` (a full type name) holding `items`.
pub(crate) fn typed_array(cx: &mut dyn CallContext, elem: &str, items: Vec<Value>) -> Value {
    match cx.types().resolve(elem, &[], &[]) {
        Some(found) => Value::Array(PsArray::typed(items, found)),
        None => Value::array(items),
    }
}

/// A `byte[]`.
pub(crate) fn byte_array(cx: &mut dyn CallContext, bytes: &[u8]) -> Value {
    typed_array(
        cx,
        "System.Byte",
        bytes.iter().map(|b| Value::Byte(*b)).collect(),
    )
}

/// A `string[]`.
pub(crate) fn string_array(cx: &mut dyn CallContext, items: &[String]) -> Value {
    typed_array(
        cx,
        "System.String",
        items.iter().map(|s| Value::string(s.as_str())).collect(),
    )
}

/// A `char[]`.
pub(crate) fn char_array(cx: &mut dyn CallContext, units: &[u16]) -> Value {
    typed_array(
        cx,
        "System.Char",
        units.iter().map(|c| Value::Char(*c)).collect(),
    )
}

/// An `int[]`.
pub(crate) fn int_array(cx: &mut dyn CallContext, items: &[i32]) -> Value {
    typed_array(
        cx,
        "System.Int32",
        items.iter().map(|n| Value::Int32(*n)).collect(),
    )
}

/// Stores `value` through a `[ref]` argument; `false` when `target` is not
/// a reference.
pub(crate) fn set_ref(target: &Value, value: Value) -> bool {
    match target {
        Value::Reference(reference) => {
            *reference.cell.write() = value;
            true
        }
        _ => false,
    }
}

/// An enum value of the emulated enum `type_name`.
pub(crate) fn enum_value(type_name: &str, number: i128) -> Value {
    match type_ref(type_name) {
        Some(found) => Value::Enum(EnumValue {
            enum_type: found,
            value: number,
        }),
        None => Value::Int64(i64::try_from(number).unwrap_or(0)),
    }
}

/// The number of an enum argument given as an enum value, a number or the
/// name (or comma separated names of a flags enum) in `names`.
pub(crate) fn enum_arg(value: &Value, names: &[(&str, i128)]) -> Option<i128> {
    if let Some(n) = plain_i128(value) {
        return Some(n);
    }
    match value {
        Value::String(text) => {
            let mut total: i128 = 0;
            for part in text.split(',') {
                let wanted = fold_case(part.trim());
                let hit = names.iter().find(|(n, _)| fold_case(n) == wanted)?;
                total |= hit.1;
            }
            Some(total)
        }
        _ => None,
    }
}

/// The elements of an argument that is a collection; a scalar is one
/// element and `$null` is none.
pub(crate) fn value_list(cx: &mut dyn CallContext, value: &Value) -> Vec<Value> {
    match value {
        Value::Null | Value::AutomationNull => Vec::new(),
        Value::Array(array) => array.to_vec(),
        Value::Instance(instance) => match instance.enumerate(cx) {
            Some(items) => items,
            None => vec![value.clone()],
        },
        other => vec![other.clone()],
    }
}

/// A file system path as .NET resolves it: relative paths are taken from
/// `[Environment]::CurrentDirectory`.
pub(crate) fn fs_path(cx: &dyn CallContext, path: &str) -> PathBuf {
    let candidate = Path::new(path);
    if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        cx.process_directory().join(candidate)
    }
}

/// Fills `buffer` with random bytes.
pub(crate) fn random_fill(buffer: &mut [u8]) {
    if getrandom::fill(buffer).is_err() {
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        for byte in buffer.iter_mut() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = (state & 0xff) as u8;
        }
    }
}

/// Formats bytes as lower-case hexadecimal.
pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
