// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::operators
// Responsibility:   Binary operators: arithmetic, comparison, patterns, formatting, ranges.
// Dependencies:     nurt_ps_syntax, fancy_regex, num_bigint, rust_decimal
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Binary operators.
//!
//! The left operand decides the conversion of the right one: `"5" + 1` is
//! `"51"`, `5 + "1"` is `6`. Comparison operators applied to an array filter
//! it. `-match` sets `$matches`, `-replace` and `-split` take .NET regular
//! expressions (served by the `fancy-regex` engine), and `-f` implements the
//! composite format strings of .NET with the `en-US` culture.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Arc, LazyLock};

use fancy_regex::Regex;
use num_bigint::BigInt;
use nurt_ps_syntax::ast::BinaryOperator;
use parking_lot::Mutex;
use rust_decimal::Decimal;

use crate::context::CallContext;
use crate::convert::{float_of, int_of, parse_number_text};
use crate::error::{ErrorCategory, RuntimeError};
use crate::interp::{Flow, Interp, R, rt_err};
use crate::lang_types::compare_text;
use crate::numfmt;
use crate::psobject::PsObject;
use crate::value::{
    DateTimeKind, PsArray, PsDateTime, PsHashtable, PsTimeSpan, Value, arg, fold_case,
};

type RegexCache = Mutex<HashMap<(String, u8), Arc<Regex>>>;

static REGEX_CACHE: LazyLock<RegexCache> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Options of a regular expression operator.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RegexFlags {
    /// Match without regard to case.
    pub(crate) ignore_case: bool,
    /// `^` and `$` match at every line.
    pub(crate) multiline: bool,
    /// `.` matches a line break.
    pub(crate) singleline: bool,
    /// Plain characters in unnamed groups do not capture.
    pub(crate) explicit_capture: bool,
    /// Ignore white space and comments in the pattern.
    pub(crate) ignore_pattern_whitespace: bool,
}

impl RegexFlags {
    /// Returns the bit set of the regular expression options.
    fn bits(self) -> u8 {
        u8::from(self.ignore_case)
            | (u8::from(self.multiline) << 1)
            | (u8::from(self.singleline) << 2)
            | (u8::from(self.explicit_capture) << 3)
            | (u8::from(self.ignore_pattern_whitespace) << 4)
    }
}

/// Compiles a .NET pattern.
pub(crate) fn compile_regex(pattern: &str, flags: RegexFlags) -> Result<Arc<Regex>, RuntimeError> {
    let key = (pattern.to_owned(), flags.bits());
    if let Some(found) = REGEX_CACHE.lock().get(&key) {
        return Ok(found.clone());
    }
    let mut prefix = String::new();
    if flags.ignore_case {
        prefix.push('i');
    }
    if flags.multiline {
        prefix.push('m');
    }
    if flags.singleline {
        prefix.push('s');
    }
    if flags.ignore_pattern_whitespace {
        prefix.push('x');
    }
    let translated = translate_pattern(pattern);
    let text = if prefix.is_empty() {
        translated
    } else {
        format!("(?{prefix}){translated}")
    };
    match Regex::new(&text) {
        Ok(regex) => {
            let regex = Arc::new(regex);
            REGEX_CACHE.lock().insert(key, regex.clone());
            Ok(regex)
        }
        Err(error) => Err(RuntimeError::new(
            "System.ArgumentException",
            format!("Invalid pattern '{pattern}' at offset 0. {error}"),
        )
        .with_id("InvalidRegex")
        .with_category(ErrorCategory::InvalidArgument)),
    }
}

/// The character at `index`, `NUL` for a position outside `chars`.
fn char_at(chars: &[char], index: usize) -> char {
    chars.get(index).copied().unwrap_or_default()
}

/// Translates the pattern to the regular expression syntax.
fn translate_pattern(pattern: &str) -> String {
    let mut result = String::with_capacity(pattern.len());
    let chars: Vec<char> = pattern.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let c = char_at(&chars, index);
        if c == '\\' && index + 1 < chars.len() {
            let next = char_at(&chars, index + 1);
            match next {
                'Z' => result.push_str("(?=\\n?\\z)"),
                'h' => result.push_str("[ \\t]"),
                _ => {
                    result.push(c);
                    result.push(next);
                }
            }
            index += 2;
            continue;
        }
        if c == '('
            && index + 2 < chars.len()
            && char_at(&chars, index + 1) == '?'
            && char_at(&chars, index + 2) == '\''
        {
            let mut end = index + 3;
            let mut name = String::new();
            while end < chars.len() && char_at(&chars, end) != '\'' {
                name.push(char_at(&chars, end));
                end += 1;
            }
            result.push_str(&format!("(?<{name}>"));
            index = end + 1;
            continue;
        }
        result.push(c);
        index += 1;
    }
    result
}

/// Matches PowerShell wildcards: `*`, `?`, `[a-z]` and the backtick escape.
pub(crate) fn wildcard_match(pattern: &str, text: &str, ignore_case: bool) -> bool {
    let pattern: Vec<char> = if ignore_case {
        fold_case(pattern).chars().collect()
    } else {
        pattern.chars().collect()
    };
    let text: Vec<char> = if ignore_case {
        fold_case(text).chars().collect()
    } else {
        text.chars().collect()
    };
    /// Returns whether the text matches the wildcard pattern.
    fn matches(pattern: &[char], text: &[char]) -> bool {
        let mut p = 0;
        let mut t = 0;
        let mut star: Option<(usize, usize)> = None;
        while t < text.len() {
            if p < pattern.len() {
                match char_at(pattern, p) {
                    '*' => {
                        star = Some((p, t));
                        p += 1;
                        continue;
                    }
                    '?' => {
                        p += 1;
                        t += 1;
                        continue;
                    }
                    '[' => {
                        if let Some((matched, next)) = match_set(pattern, p, char_at(text, t)) {
                            if matched {
                                p = next;
                                t += 1;
                                continue;
                            }
                        } else if char_at(text, t) == '[' {
                            p += 1;
                            t += 1;
                            continue;
                        }
                    }
                    '`' if p + 1 < pattern.len() => {
                        if char_at(pattern, p + 1) == char_at(text, t) {
                            p += 2;
                            t += 1;
                            continue;
                        }
                    }
                    c => {
                        if c == char_at(text, t) {
                            p += 1;
                            t += 1;
                            continue;
                        }
                    }
                }
            }
            match star {
                Some((star_p, star_t)) => {
                    p = star_p + 1;
                    t = star_t + 1;
                    star = Some((star_p, star_t + 1));
                }
                None => return false,
            }
        }
        while p < pattern.len() && char_at(pattern, p) == '*' {
            p += 1;
        }
        p == pattern.len()
    }
    matches(&pattern, &text)
}

/// Matches the character against the set of the pattern.
fn match_set(pattern: &[char], start: usize, c: char) -> Option<(bool, usize)> {
    let mut index = start + 1;
    let mut negate = false;
    if index < pattern.len() && (char_at(pattern, index) == '!' || char_at(pattern, index) == '^') {
        negate = true;
        index += 1;
    }
    let mut matched = false;
    let mut first = true;
    while index < pattern.len() {
        let current = char_at(pattern, index);
        if current == ']' && !first {
            return Some((matched != negate, index + 1));
        }
        first = false;
        if index + 2 < pattern.len()
            && char_at(pattern, index + 1) == '-'
            && char_at(pattern, index + 2) != ']'
        {
            if current <= c && c <= char_at(pattern, index + 2) {
                matched = true;
            }
            index += 3;
        } else {
            if current == c {
                matched = true;
            }
            index += 1;
        }
    }
    None
}

/// Builds the error for the division by zero.
fn divide_by_zero() -> RuntimeError {
    RuntimeError::runtime("Attempted to divide by zero.")
        .with_id("RuntimeException")
        .with_category(ErrorCategory::NotSpecified)
        .with_inner(RuntimeError::new(
            "System.DivideByZeroException",
            "Attempted to divide by zero.",
        ))
}

/// Builds the error for the operator that the type does not define.
fn operator_missing(left: &Value, name: &str) -> RuntimeError {
    let type_name = left
        .type_name()
        .map_or_else(|| "null".to_owned(), |name| format!("[{name}]"));
    RuntimeError::runtime(format!(
        "Method invocation failed because {type_name} does not contain a method named '{name}'."
    ))
    .with_id("MethodNotFound")
    .with_category(ErrorCategory::InvalidOperation)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IntClass {
    Small,
    Long,
    Unsigned,
}

/// Returns the integer class of the value.
fn int_class(value: &Value) -> Option<IntClass> {
    Some(match value {
        Value::SByte(_) | Value::Byte(_) | Value::Int16(_) | Value::UInt16(_) | Value::Int32(_) => {
            IntClass::Small
        }
        Value::UInt32(_) | Value::Int64(_) => IntClass::Long,
        Value::UInt64(_) => IntClass::Unsigned,
        _ => return None,
    })
}

/// The result of an integer operation in the type of its operands; a result
/// that overflows that type is a `Double`, as in PowerShell
/// (`[int]::MaxValue + 1` is `2147483648` of type `Double`).
fn fit_integer(value: i128, a: IntClass, b: IntClass) -> Value {
    if a == IntClass::Small && b == IntClass::Small {
        return match i32::try_from(value) {
            Ok(v) => Value::Int32(v),
            Err(_) => Value::Double(value as f64),
        };
    }
    if a != IntClass::Unsigned && b != IntClass::Unsigned {
        if let Ok(v) = i64::try_from(value) {
            return Value::Int64(v);
        }
        return Value::Double(value as f64);
    }
    if let Ok(v) = u64::try_from(value) {
        return Value::UInt64(v);
    }
    if let Ok(v) = i64::try_from(value) {
        return Value::Int64(v);
    }
    Value::Double(value as f64)
}

/// Converts the value to a decimal.
fn to_decimal(value: &Value) -> Option<Decimal> {
    match value {
        Value::Decimal(d) => Some(*d),
        other => {
            if let Some(n) = int_of(other) {
                return Decimal::from_str(&n.to_string()).ok();
            }
            None
        }
    }
}

/// Converts the value to a big integer.
fn to_bigint(value: &Value) -> Option<BigInt> {
    match value {
        Value::BigInt(b) => Some(b.as_ref().clone()),
        other => int_of(other).map(BigInt::from),
    }
}

/// Applies the arithmetic operator to the two values.
fn arithmetic(op: char, a: &Value, b: &Value) -> Result<Value, RuntimeError> {
    let has_float = matches!(a, Value::Double(_) | Value::Single(_))
        || matches!(b, Value::Double(_) | Value::Single(_));
    if has_float {
        let x = float_of(a).unwrap_or(0.0);
        let y = float_of(b).unwrap_or(0.0);
        let both_single = matches!(
            a,
            Value::Single(_)
                | Value::Byte(_)
                | Value::SByte(_)
                | Value::Int16(_)
                | Value::UInt16(_)
        ) && matches!(
            b,
            Value::Single(_)
                | Value::Byte(_)
                | Value::SByte(_)
                | Value::Int16(_)
                | Value::UInt16(_)
        ) && (matches!(a, Value::Single(_)) || matches!(b, Value::Single(_)));
        let result = match op {
            '+' => x + y,
            '-' => x - y,
            '*' => x * y,
            '/' => x / y,
            _ => x % y,
        };
        return Ok(if both_single {
            Value::Single(num_traits::AsPrimitive::<f32>::as_(result))
        } else {
            Value::Double(result)
        });
    }
    if matches!(a, Value::Decimal(_)) || matches!(b, Value::Decimal(_)) {
        let (Some(x), Some(y)) = (to_decimal(a), to_decimal(b)) else {
            let x = float_of(a).unwrap_or(0.0);
            let y = float_of(b).unwrap_or(0.0);
            return Ok(Value::Double(match op {
                '+' => x + y,
                '-' => x - y,
                '*' => x * y,
                '/' => x / y,
                _ => x % y,
            }));
        };
        let overflow = || {
            RuntimeError::runtime("Value was either too large or too small for a Decimal.")
                .with_id("RuntimeException")
        };
        let result = match op {
            '+' => x.checked_add(y),
            '-' => x.checked_sub(y),
            '*' => x.checked_mul(y),
            '/' => {
                if y.is_zero() {
                    return Err(divide_by_zero());
                }
                x.checked_div(y)
            }
            _ => {
                if y.is_zero() {
                    return Err(divide_by_zero());
                }
                x.checked_rem(y)
            }
        };
        return result.map(Value::Decimal).ok_or_else(overflow);
    }
    if matches!(a, Value::BigInt(_)) || matches!(b, Value::BigInt(_)) {
        let (Some(x), Some(y)) = (to_bigint(a), to_bigint(b)) else {
            return Ok(Value::Double(f64::NAN));
        };
        let result = match op {
            '+' => x + y,
            '-' => x - y,
            '*' => x * y,
            '/' => {
                if y == BigInt::from(0) {
                    return Err(divide_by_zero());
                }
                x / y
            }
            _ => {
                if y == BigInt::from(0) {
                    return Err(divide_by_zero());
                }
                x % y
            }
        };
        return Ok(Value::BigInt(Arc::new(result)));
    }
    let (Some(x), Some(y)) = (int_of(a), int_of(b)) else {
        return Err(RuntimeError::runtime("The operands are not numbers."));
    };
    let class_a = int_class(a).unwrap_or(IntClass::Small);
    let class_b = int_class(b).unwrap_or(IntClass::Small);
    Ok(match op {
        '+' => fit_integer(x + y, class_a, class_b),
        '-' => fit_integer(x - y, class_a, class_b),
        '*' => match x.checked_mul(y) {
            Some(v) => fit_integer(v, class_a, class_b),
            None => Value::Double(x as f64 * y as f64),
        },
        '/' => {
            if y == 0 {
                return Err(divide_by_zero());
            }
            if x % y == 0 {
                fit_integer(x / y, class_a, class_b)
            } else {
                Value::Double(x as f64 / y as f64)
            }
        }
        _ => {
            if y == 0 {
                return Err(divide_by_zero());
            }
            fit_integer(x % y, class_a, class_b)
        }
    })
}

/// Returns the bit width of the value.
fn bit_width(value: &Value) -> u32 {
    match value {
        Value::SByte(_) | Value::Byte(_) | Value::Int16(_) | Value::UInt16(_) | Value::Int32(_) => {
            32
        }
        _ => 64,
    }
}

/// Splits `text` as `-split` does for a unary operator: on runs of white
/// space, without empty entries at the ends.
fn split_whitespace_text(text: &str) -> Vec<Value> {
    text.split_whitespace().map(Value::from).collect()
}

/// Parsed pieces of a .NET composite format item.
struct FormatItem {
    index: usize,
    align: i32,
    spec: String,
}

/// Parses the item of the format string.
fn parse_format_item(body: &str) -> Result<FormatItem, String> {
    let (head, spec) = match body.split_once(':') {
        Some((head, spec)) => (head, spec.to_owned()),
        None => (body, String::new()),
    };
    let (index_text, align_text) = match head.split_once(',') {
        Some((index, align)) => (index.trim(), Some(align.trim())),
        None => (head.trim(), None),
    };
    let index = index_text
        .parse::<usize>()
        .map_err(|_| "Input string was not in a correct format.".to_owned())?;
    let align = match align_text {
        Some(text) => text
            .parse::<i32>()
            .map_err(|_| "Input string was not in a correct format.".to_owned())?,
        None => 0,
    };
    Ok(FormatItem { index, align, spec })
}

/// Formats a composite format string with the `en-US` culture.
pub(crate) fn format_string(
    format: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> Result<String, RuntimeError> {
    let format_error = |message: &str| {
        RuntimeError::runtime(format!("Error formatting a string: {message}."))
            .with_id("FormatError")
            .with_category(ErrorCategory::InvalidOperation)
    };
    let chars: Vec<char> = format.chars().collect();
    let mut result = String::new();
    let mut index = 0;
    while index < chars.len() {
        let c = char_at(&chars, index);
        if c == '{' {
            if index + 1 < chars.len() && char_at(&chars, index + 1) == '{' {
                result.push('{');
                index += 2;
                continue;
            }
            let mut end = index + 1;
            while end < chars.len() && char_at(&chars, end) != '}' {
                end += 1;
            }
            if end >= chars.len() {
                return Err(format_error("Input string was not in a correct format"));
            }
            let body: String = chars
                .get(index + 1..end)
                .unwrap_or_default()
                .iter()
                .collect();
            let item = parse_format_item(&body)
                .map_err(|message| format_error(&message[..message.len() - 1]))?;
            let Some(value) = args.get(item.index) else {
                return Err(format_error(
                    "Index (zero based) must be greater than or equal to zero and less than the size of the argument list.",
                ));
            };
            let mut text = format_argument(value, &item.spec, cx)?;
            let width = item.align.unsigned_abs() as usize;
            let length = text.chars().count();
            if length < width {
                let padding = " ".repeat(width - length);
                if item.align < 0 {
                    text.push_str(&padding);
                } else {
                    text = format!("{padding}{text}");
                }
            }
            result.push_str(&text);
            index = end + 1;
            continue;
        }
        if c == '}' {
            if index + 1 < chars.len() && char_at(&chars, index + 1) == '}' {
                result.push('}');
                index += 2;
                continue;
            }
            return Err(format_error("Input string was not in a correct format"));
        }
        result.push(c);
        index += 1;
    }
    Ok(result)
}

/// Formats the argument with the specification.
fn format_argument(
    value: &Value,
    spec: &str,
    cx: &mut dyn CallContext,
) -> Result<String, RuntimeError> {
    let format_exception = |message: String| {
        RuntimeError::runtime(format!("Error formatting a string: {message}."))
            .with_id("FormatError")
            .with_category(ErrorCategory::InvalidOperation)
    };
    match value {
        Value::Null | Value::AutomationNull => Ok(String::new()),
        v if v.is_numeric() && !spec.is_empty() => crate::lang_types::number_to_string(v, spec)
            .map_err(|error| format_exception(error.message)),
        Value::DateTime(date) => {
            let spec = if spec.is_empty() { "G" } else { spec };
            numfmt::format_datetime(spec, date.ticks, date.kind()).map_err(format_exception)
        }
        Value::TimeSpan(span) => {
            let spec = if spec.is_empty() { "c" } else { spec };
            numfmt::format_timespan(spec, span.ticks).map_err(format_exception)
        }
        Value::Enum(e) => match spec {
            "" | "G" | "g" => Ok(cx.to_text(value)),
            "D" | "d" => Ok(e.value.to_string()),
            "X" | "x" => Ok(format!("{:X}", e.value)),
            _ => Err(format_exception("Format string was not valid".to_owned())),
        },
        Value::Instance(instance) if !spec.is_empty() => {
            let instance = instance.clone();
            match instance.invoke_method("ToString", &[Value::from(spec)], cx) {
                Ok(Some(text)) => Ok(cx.to_text(&text)),
                _ => Ok(cx.to_text(value)),
            }
        }
        other => Ok(cx.to_text(other)),
    }
}

/// The text of a regular expression match as the object `$matches` and
/// `-replace` script blocks see.
pub(crate) fn match_object(caps: &fancy_regex::Captures<'_, str>, regex: &Regex) -> Value {
    let whole = caps.get(0);
    let object = PsObject::custom();
    object.set_note("Success", Value::Bool(true));
    object.set_note("Value", Value::from(whole.map_or("", |m| m.as_str())));
    object.set_note(
        "Index",
        Value::Int32(whole.map_or(0, |m| num_traits::AsPrimitive::<i32>::as_(m.start()))),
    );
    object.set_note(
        "Length",
        Value::Int32(whole.map_or(0, |m| {
            num_traits::AsPrimitive::<i32>::as_(m.as_str().chars().count())
        })),
    );
    let groups = PsHashtable::new(true);
    for (index, name) in regex.capture_names().enumerate() {
        let group = caps.get(index);
        let item = PsObject::custom();
        item.set_note("Success", Value::Bool(group.is_some()));
        item.set_note(
            "Name",
            Value::from(name.map_or_else(|| index.to_string(), str::to_owned)),
        );
        item.set_note("Value", Value::from(group.map_or("", |m| m.as_str())));
        item.set_note(
            "Index",
            Value::Int32(group.map_or(0, |m| num_traits::AsPrimitive::<i32>::as_(m.start()))),
        );
        item.set_note(
            "Length",
            Value::Int32(group.map_or(0, |m| {
                num_traits::AsPrimitive::<i32>::as_(m.as_str().chars().count())
            })),
        );
        let item = Value::Object(Arc::new(item));
        groups.insert(
            Value::Int32(num_traits::AsPrimitive::<i32>::as_(index)),
            item.clone(),
        );
        if let Some(name) = name {
            groups.insert(Value::from(name), item);
        }
    }
    object.set_note("Groups", Value::Hashtable(groups));
    Value::Object(Arc::new(object))
}

/// Expands the replacement template with the captures.
fn expand_replacement(
    template: &str,
    caps: &fancy_regex::Captures<'_, str>,
    regex: &Regex,
    input: &str,
) -> String {
    let chars: Vec<char> = template.chars().collect();
    let mut result = String::new();
    let mut index = 0;
    let group_count = regex.captures_len();
    while index < chars.len() {
        let c = char_at(&chars, index);
        if c != '$' || index + 1 >= chars.len() {
            result.push(c);
            index += 1;
            continue;
        }
        let next = char_at(&chars, index + 1);
        match next {
            '$' => {
                result.push('$');
                index += 2;
            }
            '&' => {
                result.push_str(caps.get(0).map_or("", |m| m.as_str()));
                index += 2;
            }
            '`' => {
                let start = caps.get(0).map_or(0, |m| m.start());
                result.push_str(&input[..start]);
                index += 2;
            }
            '\'' => {
                let end = caps.get(0).map_or(0, |m| m.end());
                result.push_str(&input[end..]);
                index += 2;
            }
            '_' => {
                result.push_str(input);
                index += 2;
            }
            '{' => {
                let mut end = index + 2;
                let mut name = String::new();
                while end < chars.len() && char_at(&chars, end) != '}' {
                    name.push(char_at(&chars, end));
                    end += 1;
                }
                if end < chars.len() {
                    let value = match name.parse::<usize>() {
                        Ok(number) if number < group_count => {
                            Some(caps.get(number).map_or("", |m| m.as_str()).to_owned())
                        }
                        Ok(_) => None,
                        Err(_) => caps.name(&name).map(|m| m.as_str().to_owned()),
                    };
                    match value {
                        Some(text) => result.push_str(&text),
                        None => {
                            result.push_str("${");
                            result.push_str(&name);
                            result.push('}');
                        }
                    }
                    index = end + 1;
                } else {
                    result.push('$');
                    index += 1;
                }
            }
            digit if digit.is_ascii_digit() => {
                let mut end = index + 1;
                let mut digits = String::new();
                while end < chars.len() && char_at(&chars, end).is_ascii_digit() {
                    digits.push(char_at(&chars, end));
                    end += 1;
                }
                let mut take = digits.len();
                let mut chosen: Option<usize> = None;
                while take > 0 {
                    if let Ok(number) = digits[..take].parse::<usize>()
                        && number < group_count
                    {
                        chosen = Some(number);
                        break;
                    }
                    take -= 1;
                }
                match chosen {
                    Some(number) => {
                        result.push_str(caps.get(number).map_or("", |m| m.as_str()));
                        index += 1 + take;
                    }
                    None => {
                        result.push('$');
                        index += 1;
                    }
                }
            }
            _ => {
                result.push('$');
                index += 1;
            }
        }
    }
    result
}

/// Returns the regular expression flags of the options text.
fn regex_flags_from_options(text: &str) -> RegexFlags {
    let mut flags = RegexFlags::default();
    for option in text.split(',') {
        match option.trim().to_ascii_lowercase().as_str() {
            "ignorecase" => flags.ignore_case = true,
            "multiline" => flags.multiline = true,
            "singleline" => flags.singleline = true,
            "explicitcapture" => flags.explicit_capture = true,
            "ignorepatternwhitespace" => flags.ignore_pattern_whitespace = true,
            _ => {}
        }
    }
    flags
}

/// The operator class and case sensitivity of a comparison operator.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cmp {
    Eq,
    Ne,
    Ge,
    Gt,
    Lt,
    Le,
    Like,
    NotLike,
    Match,
    NotMatch,
}

/// Returns the comparison of the operator and whether it is negated.
fn comparison_of(op: BinaryOperator) -> Option<(Cmp, bool)> {
    use BinaryOperator as B;
    Some(match op {
        B::Ieq => (Cmp::Eq, false),
        B::Ceq => (Cmp::Eq, true),
        B::Ine => (Cmp::Ne, false),
        B::Cne => (Cmp::Ne, true),
        B::Ige => (Cmp::Ge, false),
        B::Cge => (Cmp::Ge, true),
        B::Igt => (Cmp::Gt, false),
        B::Cgt => (Cmp::Gt, true),
        B::Ilt => (Cmp::Lt, false),
        B::Clt => (Cmp::Lt, true),
        B::Ile => (Cmp::Le, false),
        B::Cle => (Cmp::Le, true),
        B::Ilike => (Cmp::Like, false),
        B::Clike => (Cmp::Like, true),
        B::Inotlike => (Cmp::NotLike, false),
        B::Cnotlike => (Cmp::NotLike, true),
        B::Imatch => (Cmp::Match, false),
        B::Cmatch => (Cmp::Match, true),
        B::Inotmatch => (Cmp::NotMatch, false),
        B::Cnotmatch => (Cmp::NotMatch, true),
        _ => return None,
    })
}

impl Interp {
    /// Evaluates a binary operator whose operands are already evaluated.
    /// `-and`, `-or`, `-xor`, `??` and `-is` are handled by the caller.
    pub(crate) fn binary_op(&mut self, op: BinaryOperator, left: Value, right: Value) -> R<Value> {
        use BinaryOperator as B;
        if let Some((cmp, case_sensitive)) = comparison_of(op) {
            return self.comparison(cmp, case_sensitive, left, right);
        }
        match op {
            B::Plus => self.add_values(left, right),
            B::Minus | B::Multiply | B::Divide | B::Rem => self.arith_values(op, left, right),
            B::Band | B::Bor | B::Bxor | B::Shl | B::Shr => self.bit_values(op, &left, &right),
            B::Format => {
                let format = self.text_of(&left);
                let args = match &right {
                    Value::Array(array) => array.to_vec(),
                    other => vec![other.clone()],
                };
                Ok(Value::from(format_string(&format, &args, self)?))
            }
            B::DotDot => self.range_values(&left, &right),
            B::Join => {
                let separator = self.text_of(&right);
                self.join_values(&left, &separator)
            }
            B::Ireplace | B::Creplace => self.replace_operator(left, right, op == B::Creplace),
            B::Isplit | B::Csplit => self.split_operator(left, right, op == B::Csplit),
            B::Icontains | B::Ccontains | B::Inotcontains | B::Cnotcontains => {
                let case_sensitive = matches!(op, B::Ccontains | B::Cnotcontains);
                let negate = matches!(op, B::Inotcontains | B::Cnotcontains);
                let found = self.contains_value(&left, &right, case_sensitive);
                Ok(Value::Bool(found != negate))
            }
            B::Iin | B::Cin | B::Inotin | B::Cnotin => {
                let case_sensitive = matches!(op, B::Cin | B::Cnotin);
                let negate = matches!(op, B::Inotin | B::Cnotin);
                let found = self.contains_value(&right, &left, case_sensitive);
                Ok(Value::Bool(found != negate))
            }
            B::As => {
                let Value::Type(target) = &right else {
                    return Err(rt_err("The right operand of -as must be a type."));
                };
                match self.convert_value(&left, target) {
                    Ok(value) => Ok(value),
                    Err(_) => Ok(Value::Null),
                }
            }
            B::Is | B::IsNot => {
                let Value::Type(target) = &right else {
                    return Err(rt_err("The right operand of -is must be a type."));
                };
                let result = self.value_is_type(&left, target);
                Ok(Value::Bool(result == (op == B::Is)))
            }
            _ => Err(rt_err(format!(
                "The operator {op:?} is not supported here."
            ))),
        }
    }

    /// `-is`.
    pub(crate) fn value_is_type(&self, value: &Value, target: &crate::types::TypeRef) -> bool {
        if value.is_null() {
            return false;
        }
        if target.is_instance(value) {
            return true;
        }
        if let Value::Object(object) = value
            && let Some(base) = object.base_value()
        {
            return target.is_instance(&base);
        }
        let name = target.full_name();
        match value {
            Value::Array(_) => name == "System.Array" || name == "System.Collections.IEnumerable",
            Value::Instance(instance) => {
                let mut current = Some(instance.ps_type());
                while let Some(ty) = current {
                    if ty.interfaces().iter().any(|i| i.eq_ignore_ascii_case(name)) {
                        return true;
                    }
                    current = ty.base_type();
                }
                false
            }
            _ => false,
        }
    }

    /// Compares the values with the comparison operator.
    fn comparison(&mut self, cmp: Cmp, cs: bool, left: Value, right: Value) -> R<Value> {
        let items = match &left {
            Value::Array(array) => Some(array.to_vec()),
            _ => None,
        };
        if let Some(items) = items {
            let mut selected = Vec::new();
            for item in items {
                if self.compare_scalar(cmp, cs, &item, &right, false)? {
                    selected.push(item);
                }
            }
            return Ok(Value::array(selected));
        }
        let result = self.compare_scalar(cmp, cs, &left, &right, true)?;
        Ok(Value::Bool(result))
    }

    /// Compares one value; `set_matches` is false for the elements of an
    /// array, whose `-match` leaves `$matches` unchanged.
    fn compare_scalar(
        &mut self,
        cmp: Cmp,
        cs: bool,
        left: &Value,
        right: &Value,
        set_matches: bool,
    ) -> R<bool> {
        Ok(match cmp {
            Cmp::Eq => self.values_equal(left, right, cs),
            Cmp::Ne => !self.values_equal(left, right, cs),
            Cmp::Ge | Cmp::Gt | Cmp::Lt | Cmp::Le => {
                let order = self.compare_ordering(left, right, cs)?;
                match cmp {
                    Cmp::Ge => order != Ordering::Less,
                    Cmp::Gt => order == Ordering::Greater,
                    Cmp::Lt => order == Ordering::Less,
                    _ => order != Ordering::Greater,
                }
            }
            Cmp::Like | Cmp::NotLike => {
                let text = self.text_of(left);
                let pattern = self.text_of(right);
                let found = wildcard_match(&pattern, &text, !cs);
                found == (cmp == Cmp::Like)
            }
            Cmp::Match | Cmp::NotMatch => {
                let text = self.text_of(left);
                let pattern = self.text_of(right);
                let flags = RegexFlags {
                    ignore_case: !cs,
                    ..RegexFlags::default()
                };
                let regex = compile_regex(&pattern, flags)?;
                let captured = match regex.captures(text.as_str()) {
                    Ok(captured) => captured,
                    Err(error) => {
                        return Err(RuntimeError::runtime(format!(
                            "The regular expression matching failed: {error}"
                        ))
                        .into());
                    }
                };
                match captured {
                    Some(caps) => {
                        if cmp == Cmp::Match && set_matches {
                            let table = self.matches_table(&caps, &regex);
                            self.set_plain("matches", Value::Hashtable(table));
                        }
                        cmp == Cmp::Match
                    }
                    None => cmp == Cmp::NotMatch,
                }
            }
        })
    }

    /// Builds the table of the matches of the captures.
    fn matches_table(
        &mut self,
        caps: &fancy_regex::Captures<'_, str>,
        regex: &Regex,
    ) -> PsHashtable {
        let table = PsHashtable::new(false);
        let names: Vec<Option<&str>> = regex.capture_names().collect();
        for (index, name) in names.iter().enumerate() {
            if name.is_none()
                && let Some(group) = caps.get(index)
            {
                table.insert(
                    Value::Int32(num_traits::AsPrimitive::<i32>::as_(index)),
                    Value::from(group.as_str()),
                );
            }
        }
        for (index, name) in names.iter().enumerate() {
            if let Some(name) = name
                && let Some(group) = caps.get(index)
            {
                table.insert(Value::from(*name), Value::from(group.as_str()));
            }
        }
        table
    }

    /// Whether two values are equal as `-eq` decides.
    pub(crate) fn values_equal(&mut self, left: &Value, right: &Value, cs: bool) -> bool {
        match (left, right) {
            (l, r) if l.is_null() || r.is_null() => l.is_null() && r.is_null(),
            (Value::String(a), _) => {
                let b = self.text_of(right);
                if cs {
                    **a == *b
                } else {
                    fold_case(a) == fold_case(&b)
                }
            }
            (Value::Char(a), _) => match right {
                Value::Char(b) => {
                    if cs {
                        a == b
                    } else {
                        fold_case(&self.text_of(left)) == fold_case(&self.text_of(right))
                    }
                }
                Value::String(b) => {
                    let a = self.text_of(left);
                    if cs {
                        a == **b
                    } else {
                        fold_case(&a) == fold_case(b)
                    }
                }
                other => match self.number_for(other) {
                    Some(n) => float_of(&n) == Some(f64::from(*a)),
                    None => false,
                },
            },
            (Value::Bool(a), _) | (Value::Switch(a), _) => *a == self.truth(right),
            (l, _) if l.is_numeric() => {
                let Some(r) = self.number_for(right) else {
                    return false;
                };
                self.numbers_equal(l, &r)
            }
            (Value::Enum(a), _) => match right {
                Value::Enum(b) => {
                    a.value == b.value && a.enum_type.full_name() == b.enum_type.full_name()
                }
                Value::String(name) => {
                    self.enum_text(a).eq_ignore_ascii_case(name)
                        || name
                            .split(',')
                            .map(str::trim)
                            .collect::<Vec<_>>()
                            .join(", ")
                            .eq_ignore_ascii_case(&self.enum_text(a))
                }
                other => int_of(other) == Some(a.value),
            },
            (Value::DateTime(a), _) => {
                match self.convert_prim_quiet(right, crate::convert::Prim::DateTime) {
                    Some(Value::DateTime(b)) => a.ticks == b.ticks,
                    _ => false,
                }
            }
            (Value::TimeSpan(a), _) => {
                match self.convert_prim_quiet(right, crate::convert::Prim::TimeSpan) {
                    Some(Value::TimeSpan(b)) => a.ticks == b.ticks,
                    _ => false,
                }
            }
            (Value::Instance(a), _) => {
                if let Value::Instance(b) = right
                    && Arc::ptr_eq(a, b)
                {
                    return true;
                }
                let a = a.clone();
                a.equals(right, self)
            }
            (Value::Object(a), _) => match a.base_value() {
                Some(base) => self.values_equal(&base, right, cs),
                None => matches!(right, Value::Object(b) if Arc::ptr_eq(a, b)),
            },
            (Value::Array(a), Value::Array(b)) => a.same(b),
            (Value::Hashtable(a), Value::Hashtable(b)) => Arc::ptr_eq(&a.data, &b.data),
            (Value::Type(a), Value::Type(b)) => a.full_name().eq_ignore_ascii_case(b.full_name()),
            (Value::ScriptBlock(a), Value::ScriptBlock(b)) => Arc::ptr_eq(a, b),
            (a, b) => a == b,
        }
    }

    /// Converts the value to the primitive type without raising errors.
    fn convert_prim_quiet(&mut self, value: &Value, prim: crate::convert::Prim) -> Option<Value> {
        self.convert_prim(value, prim).ok()
    }

    /// Returns the numeric value of the value.
    fn number_for(&mut self, value: &Value) -> Option<Value> {
        match value {
            v if v.is_numeric() => Some(v.clone()),
            Value::Char(c) => Some(Value::Int32(i32::from(*c))),
            Value::Bool(b) => Some(Value::Int32(i32::from(*b))),
            Value::String(text) => {
                if text.trim().is_empty() {
                    return Some(Value::Int32(0));
                }
                parse_number_text(text)
            }
            Value::Enum(e) => i64::try_from(e.value).ok().map(Value::Int64),
            _ => None,
        }
    }

    /// Returns whether the two numbers are equal.
    fn numbers_equal(&self, a: &Value, b: &Value) -> bool {
        match (int_of(a), int_of(b)) {
            (Some(x), Some(y)) => x == y,
            _ => {
                if let (Value::Decimal(x), Some(y)) = (a, to_decimal(b)) {
                    return *x == y;
                }
                if let (Some(x), Value::Decimal(y)) = (to_decimal(a), b) {
                    return x == *y;
                }
                if let (Value::BigInt(x), Value::BigInt(y)) = (a, b) {
                    return x == y;
                }
                match (float_of(a), float_of(b)) {
                    (Some(x), Some(y)) => x.partial_cmp(&y) == Some(std::cmp::Ordering::Equal),
                    _ => false,
                }
            }
        }
    }

    /// Orders two values as `-lt` and `Sort-Object` do.
    pub(crate) fn compare_ordering(
        &mut self,
        left: &Value,
        right: &Value,
        cs: bool,
    ) -> Result<Ordering, RuntimeError> {
        match (left, right) {
            (l, r) if l.is_null() && r.is_null() => Ok(Ordering::Equal),
            (l, _) if l.is_null() => Ok(Ordering::Less),
            (_, r) if r.is_null() => Ok(Ordering::Greater),
            (Value::String(a), _) => {
                let b = self.text_of(right);
                Ok(compare_text(a, &b, cs))
            }
            (Value::Char(_), Value::Char(_)) => {
                let a = self.text_of(left);
                let b = self.text_of(right);
                Ok(compare_text(&a, &b, cs))
            }
            (l, _) if l.is_numeric() || matches!(l, Value::Char(_)) => {
                let a = self.number_for(l).unwrap_or(Value::Int32(0));
                let b = match self.number_for(right) {
                    Some(b) => b,
                    None => self.convert_prim(right, crate::convert::Prim::Double)?,
                };
                Ok(self.compare_numbers(&a, &b))
            }
            (Value::Bool(a), _) => {
                let b = self.truth(right);
                Ok(a.cmp(&b))
            }
            (Value::DateTime(a), _) => {
                match self.convert_prim(right, crate::convert::Prim::DateTime)? {
                    Value::DateTime(b) => Ok(a.ticks.cmp(&b.ticks)),
                    _ => Ok(Ordering::Equal),
                }
            }
            (Value::TimeSpan(a), _) => {
                match self.convert_prim(right, crate::convert::Prim::TimeSpan)? {
                    Value::TimeSpan(b) => Ok(a.ticks.cmp(&b.ticks)),
                    _ => Ok(Ordering::Equal),
                }
            }
            (Value::Enum(a), _) => match right {
                Value::Enum(b) => Ok(a.value.cmp(&b.value)),
                other => match int_of(other) {
                    Some(n) => Ok(a.value.cmp(&n)),
                    None => Ok(compare_text(&self.enum_text(a), &self.text_of(other), cs)),
                },
            },
            (Value::Instance(a), _) => {
                let a = a.clone();
                match a.compare(right, self) {
                    Some(order) => Ok(order),
                    None => Err(self.not_comparable(left)),
                }
            }
            (Value::Object(a), _) => match a.base_value() {
                Some(base) => self.compare_ordering(&base, right, cs),
                None => Err(self.not_comparable(left)),
            },
            _ => Err(self.not_comparable(left)),
        }
    }

    /// Builds the error for the value that cannot be compared.
    fn not_comparable(&mut self, value: &Value) -> RuntimeError {
        let name = value.type_name().unwrap_or_default();
        RuntimeError::runtime(format!(
            "Cannot compare \"{name}\" because it is not IComparable."
        ))
        .with_id("NotIcomparable")
        .with_category(ErrorCategory::InvalidArgument)
    }

    /// Compares the two numbers.
    fn compare_numbers(&self, a: &Value, b: &Value) -> Ordering {
        if let (Some(x), Some(y)) = (int_of(a), int_of(b)) {
            return x.cmp(&y);
        }
        if let (Value::Decimal(x), Some(y)) = (a, to_decimal(b)) {
            return x.cmp(&y);
        }
        if let (Some(x), Value::Decimal(y)) = (to_decimal(a), b) {
            return x.cmp(y);
        }
        if let (Value::BigInt(x), Value::BigInt(y)) = (a, b) {
            return x.cmp(y);
        }
        let x = float_of(a).unwrap_or(0.0);
        let y = float_of(b).unwrap_or(0.0);
        x.partial_cmp(&y).unwrap_or(Ordering::Equal)
    }

    /// Returns whether the collection contains the value.
    fn contains_value(&mut self, collection: &Value, needle: &Value, cs: bool) -> bool {
        let items = match collection {
            Value::Array(array) => array.to_vec(),
            Value::Null | Value::AutomationNull => return false,
            other => match self.enumerate_value(other) {
                Some(items) => items,
                None => vec![other.clone()],
            },
        };
        items.iter().any(|item| self.values_equal(item, needle, cs))
    }

    /// Returns the numeric operand of the operator.
    fn operand_number(&mut self, value: &Value, op: &str) -> R<Value> {
        match value {
            v if v.is_numeric() => Ok(v.clone()),
            Value::Char(c) => Ok(Value::Int32(i32::from(*c))),
            Value::Null | Value::AutomationNull => Ok(Value::Int32(0)),
            Value::Bool(b) => Ok(Value::Int32(i32::from(*b))),
            Value::String(_) | Value::Enum(_) => {
                let target = self.convert_prim(value, crate::convert::Prim::Int32);
                match parse_number_for_op(value) {
                    Some(number) => Ok(number),
                    None => match target {
                        Ok(n) => Ok(n),
                        Err(error) => Err(error.into()),
                    },
                }
            }
            Value::Array(array) if array.len() == 1 => {
                let first = array.to_vec().remove(0);
                self.operand_number(&first, op)
            }
            other => {
                let _ = op;
                let from = other.type_name().unwrap_or_default();
                let text = self.text_of(other);
                Err(RuntimeError::invalid_cast(&text, &from, "System.Int32").into())
            }
        }
    }

    /// `+`.
    pub(crate) fn add_values(&mut self, left: Value, right: Value) -> R<Value> {
        match &left {
            Value::Null | Value::AutomationNull => {
                return Ok(match right {
                    Value::AutomationNull => Value::Null,
                    other => other,
                });
            }
            Value::String(text) => {
                let tail = self.text_of(&right);
                return Ok(Value::from(format!("{text}{tail}")));
            }
            Value::Array(array) => {
                let mut items = array.to_vec();
                match &right {
                    Value::Array(other) => items.extend(other.to_vec()),
                    Value::AutomationNull => {}
                    other => items.push(other.clone()),
                }
                return Ok(Value::array(items));
            }
            Value::Hashtable(a) => {
                if let Value::Hashtable(b) = &right {
                    let merged = PsHashtable::new(a.is_ordered());
                    for (key, value) in a.entries() {
                        merged.insert(key, value);
                    }
                    for (key, value) in b.entries() {
                        if merged.contains_key(&key) {
                            let key_text = self.text_of(&key);
                            return Err(RuntimeError::new(
                                "System.ArgumentException",
                                format!("Item has already been added. Key in dictionary: '{key_text}'  Key being added: '{key_text}'"),
                            )
                            .into());
                        }
                        merged.insert(key, value);
                    }
                    return Ok(Value::Hashtable(merged));
                }
                return Err(operator_missing(&left, "op_Addition").into());
            }
            Value::DateTime(date) => {
                return match &right {
                    Value::TimeSpan(span) => Ok(Value::DateTime(PsDateTime::new(
                        date.ticks + span.ticks,
                        date.kind(),
                    ))),
                    other => {
                        let converted = self.convert_prim(other, crate::convert::Prim::TimeSpan)?;
                        match converted {
                            Value::TimeSpan(span) => Ok(Value::DateTime(PsDateTime::new(
                                date.ticks + span.ticks,
                                date.kind(),
                            ))),
                            _ => Err(operator_missing(&left, "op_Addition").into()),
                        }
                    }
                };
            }
            Value::TimeSpan(span) => {
                return match &right {
                    Value::TimeSpan(other) => Ok(Value::TimeSpan(PsTimeSpan::from_ticks(
                        span.ticks + other.ticks,
                    ))),
                    Value::DateTime(date) => Ok(Value::DateTime(PsDateTime::new(
                        date.ticks + span.ticks,
                        date.kind(),
                    ))),
                    _ => Err(operator_missing(&left, "op_Addition").into()),
                };
            }
            Value::Object(object) if object.base_value().is_none() => {
                return Err(operator_missing(&left, "op_Addition").into());
            }
            Value::Instance(_) | Value::ScriptBlock(_) | Value::Type(_) | Value::Reference(_) => {
                return Err(operator_missing(&left, "op_Addition").into());
            }
            Value::Object(object) => {
                if let Some(base) = object.base_value() {
                    return self.add_values(base, right);
                }
            }
            _ => {}
        }
        let a = self.operand_number(&left, "+")?;
        let b = self.operand_number(&right, "+")?;
        Ok(arithmetic('+', &a, &b)?)
    }

    /// Applies the arithmetic operator to the values.
    fn arith_values(&mut self, op: BinaryOperator, left: Value, right: Value) -> R<Value> {
        let symbol = match op {
            BinaryOperator::Minus => '-',
            BinaryOperator::Multiply => '*',
            BinaryOperator::Divide => '/',
            _ => '%',
        };
        if symbol == '*' {
            match &left {
                Value::String(text) => {
                    let count = self.operand_number(&right, "*")?;
                    let n = int_of(&count).unwrap_or(0);
                    if n < 0 {
                        return Err(RuntimeError::runtime(
                            "The number of repetitions must be a non-negative number.",
                        )
                        .into());
                    }
                    if (text.len() as i128).saturating_mul(n) > 1_000_000_000 {
                        return Err(RuntimeError::new(
                            "System.OutOfMemoryException",
                            "Array dimensions exceeded supported range.",
                        )
                        .into());
                    }
                    return Ok(Value::from(
                        text.repeat(num_traits::AsPrimitive::<usize>::as_(n)),
                    ));
                }
                Value::Array(array) => {
                    let count = self.operand_number(&right, "*")?;
                    let n =
                        num_traits::AsPrimitive::<usize>::as_(int_of(&count).unwrap_or(0).max(0));
                    let items = array.to_vec();
                    let mut repeated = Vec::with_capacity(items.len() * n);
                    for _ in 0..n {
                        repeated.extend(items.iter().cloned());
                    }
                    return Ok(Value::array(repeated));
                }
                Value::TimeSpan(span) => {
                    let factor = self.operand_number(&right, "*")?;
                    let f = float_of(&factor).unwrap_or(0.0);
                    return Ok(Value::TimeSpan(PsTimeSpan::from_ticks(
                        num_traits::AsPrimitive::<i64>::as_((span.ticks as f64 * f).round()),
                    )));
                }
                _ => {}
            }
        }
        if symbol == '-' {
            match (&left, &right) {
                (Value::DateTime(a), Value::DateTime(b)) => {
                    return Ok(Value::TimeSpan(PsTimeSpan::from_ticks(a.ticks - b.ticks)));
                }
                (Value::DateTime(a), Value::TimeSpan(b)) => {
                    return Ok(Value::DateTime(PsDateTime::new(
                        a.ticks - b.ticks,
                        a.kind(),
                    )));
                }
                (Value::TimeSpan(a), Value::TimeSpan(b)) => {
                    return Ok(Value::TimeSpan(PsTimeSpan::from_ticks(a.ticks - b.ticks)));
                }
                _ => {}
            }
        }
        if matches!(
            left,
            Value::Array(_) | Value::Hashtable(_) | Value::Instance(_)
        ) || matches!(&left, Value::Object(o) if o.base_value().is_none())
        {
            let name = match op {
                BinaryOperator::Minus => "op_Subtraction",
                BinaryOperator::Multiply => "op_Multiply",
                BinaryOperator::Divide => "op_Division",
                _ => "op_Modulus",
            };
            return Err(operator_missing(&left, name).into());
        }
        let a = self.operand_number(&left, "-")?;
        let b = self.operand_number(&right, "-")?;
        Ok(arithmetic(symbol, &a, &b)?)
    }

    /// Applies the bitwise operator to the values.
    fn bit_values(&mut self, op: BinaryOperator, left: &Value, right: &Value) -> R<Value> {
        let a = self.operand_number(left, "-band")?;
        let b = self.operand_number(right, "-band")?;
        let (Some(x), Some(y)) = (int_of(&a), int_of(&b)) else {
            let (fx, fy) = (float_of(&a).unwrap_or(0.0), float_of(&b).unwrap_or(0.0));
            let (Some(x), Some(y)) = (
                crate::convert::round_to_i128(fx),
                crate::convert::round_to_i128(fy),
            ) else {
                return Err(rt_err(
                    "Cannot convert the operands of the bitwise operator to integers.",
                ));
            };
            return Ok(Self::bit_result(op, x, y, 64));
        };
        let width = bit_width(&a).max(bit_width(&b));
        Ok(Self::bit_result(op, x, y, width))
    }

    /// Builds the result of the bitwise operator.
    fn bit_result(op: BinaryOperator, x: i128, y: i128, width: u32) -> Value {
        let result: i128 = match op {
            BinaryOperator::Band => x & y,
            BinaryOperator::Bor => x | y,
            BinaryOperator::Bxor => x ^ y,
            BinaryOperator::Shl => {
                let shift = num_traits::AsPrimitive::<u32>::as_(y) % width;
                if width == 32 {
                    i128::from(num_traits::AsPrimitive::<i32>::as_(x).wrapping_shl(shift))
                } else {
                    i128::from(num_traits::AsPrimitive::<i64>::as_(x).wrapping_shl(shift))
                }
            }
            _ => {
                let shift = num_traits::AsPrimitive::<u32>::as_(y) % width;
                if width == 32 {
                    i128::from(num_traits::AsPrimitive::<i32>::as_(x).wrapping_shr(shift))
                } else {
                    i128::from(num_traits::AsPrimitive::<i64>::as_(x).wrapping_shr(shift))
                }
            }
        };
        if width == 32 {
            Value::Int32(num_traits::AsPrimitive::<i32>::as_(result))
        } else {
            Value::Int64(num_traits::AsPrimitive::<i64>::as_(result))
        }
    }

    /// Builds the range of the two values.
    fn range_values(&mut self, left: &Value, right: &Value) -> R<Value> {
        let as_char = |value: &Value| -> Option<u32> {
            match value {
                Value::Char(c) => Some(u32::from(*c)),
                Value::String(text) => {
                    let mut chars = text.chars();
                    match (chars.next(), chars.next()) {
                        (Some(c), None) if !c.is_ascii_digit() => Some(c as u32),
                        _ => None,
                    }
                }
                _ => None,
            }
        };
        if let (Some(a), Some(b)) = (as_char(left), as_char(right)) {
            let items: Vec<Value> = if a <= b {
                (a..=b)
                    .map(|c| Value::Char(num_traits::AsPrimitive::<u16>::as_(c)))
                    .collect()
            } else {
                (b..=a)
                    .rev()
                    .map(|c| Value::Char(num_traits::AsPrimitive::<u16>::as_(c)))
                    .collect()
            };
            return Ok(Value::array(items));
        }
        let to_bound = |ip: &mut Interp, value: &Value| -> R<i64> {
            let number = ip.convert_prim(value, crate::convert::Prim::Int64).map_err(|_| {
                let text = ip.text_of(value);
                Flow::from(
                    RuntimeError::runtime(format!(
                        "Cannot convert value \"{text}\" to type \"System.Int32\". Error: \"Input string was not in a correct format.\""
                    ))
                    .with_id("RangeError"),
                )
            })?;
            Ok(num_traits::AsPrimitive::<i64>::as_(
                int_of(&number).unwrap_or(0),
            ))
        };
        let a = to_bound(self, left)?;
        let b = to_bound(self, right)?;
        let count = (a - b).unsigned_abs() + 1;
        if count > 50_000_000 {
            return Err(RuntimeError::runtime("The range is too large.").into());
        }
        let fits = |n: i64| i32::try_from(n).is_ok();
        let items: Vec<Value> = if a <= b {
            (a..=b)
                .map(|n| {
                    if fits(n) {
                        Value::Int32(num_traits::AsPrimitive::<i32>::as_(n))
                    } else {
                        Value::Int64(n)
                    }
                })
                .collect()
        } else {
            (b..=a)
                .rev()
                .map(|n| {
                    if fits(n) {
                        Value::Int32(num_traits::AsPrimitive::<i32>::as_(n))
                    } else {
                        Value::Int64(n)
                    }
                })
                .collect()
        };
        Ok(Value::Array(PsArray::new(items)))
    }

    /// `-join` with a separator.
    pub(crate) fn join_values(&mut self, collection: &Value, separator: &str) -> R<Value> {
        let items = match collection {
            Value::Array(array) => array.to_vec(),
            Value::Null | Value::AutomationNull => Vec::new(),
            other => match self.enumerate_value(other) {
                Some(items) => items,
                None => vec![other.clone()],
            },
        };
        let mut parts = Vec::with_capacity(items.len());
        for item in &items {
            parts.push(self.text_of(item));
        }
        Ok(Value::from(parts.join(separator)))
    }

    /// Unary `-split`.
    pub(crate) fn split_unary(&mut self, value: &Value) -> R<Value> {
        let items = match value {
            Value::Array(array) => array.to_vec(),
            other => vec![other.clone()],
        };
        let mut result = Vec::new();
        for item in &items {
            let text = self.text_of(item);
            result.extend(split_whitespace_text(&text));
        }
        Ok(Value::array(result))
    }

    /// Applies the replace operator.
    fn replace_operator(&mut self, left: Value, right: Value, cs: bool) -> R<Value> {
        let (pattern_value, replacement) = match &right {
            Value::Array(array) => {
                let items = array.to_vec();
                match items.len() {
                    0 => return Err(rt_err("The -replace operator requires a pattern.")),
                    1 => (arg(&items, 0), Value::from("")),
                    _ => (arg(&items, 0), arg(&items, 1)),
                }
            }
            other => (other.clone(), Value::from("")),
        };
        let pattern = self.text_of(&pattern_value);
        let flags = RegexFlags {
            ignore_case: !cs,
            ..RegexFlags::default()
        };
        let regex = compile_regex(&pattern, flags)?;
        let inputs = match &left {
            Value::Array(array) => array.to_vec(),
            other => vec![other.clone()],
        };
        let mut outputs = Vec::with_capacity(inputs.len());
        for input in &inputs {
            let text = self.text_of(input);
            let replaced = self.replace_in(&text, &regex, &replacement)?;
            outputs.push(Value::from(replaced));
        }
        if matches!(left, Value::Array(_)) {
            Ok(Value::array(outputs))
        } else {
            Ok(outputs.into_iter().next().unwrap_or(Value::from("")))
        }
    }

    /// Replaces every match of `regex` in `text`.
    pub(crate) fn replace_in(
        &mut self,
        text: &str,
        regex: &Regex,
        replacement: &Value,
    ) -> R<String> {
        let mut result = String::new();
        let mut last = 0;
        let template = match replacement {
            Value::ScriptBlock(_) => None,
            other => Some(self.text_of(other)),
        };
        let mut all = Vec::new();
        for caps in regex.captures_iter(text) {
            match caps {
                Ok(caps) => all.push(caps),
                Err(error) => {
                    return Err(RuntimeError::runtime(format!(
                        "The regular expression matching failed: {error}"
                    ))
                    .into());
                }
            }
        }
        for caps in all {
            let Some(whole) = caps.get(0) else { continue };
            result.push_str(&text[last..whole.start()]);
            match (&template, replacement) {
                (Some(template), _) => {
                    result.push_str(&expand_replacement(template, &caps, regex, text));
                }
                (None, Value::ScriptBlock(block)) => {
                    let object = match_object(&caps, regex);
                    let output = self.invoke_script_block_values(block, Some(object), vec![])?;
                    let mut piece = String::new();
                    for value in &output {
                        piece.push_str(&self.text_of(value));
                    }
                    result.push_str(&piece);
                }
                (None, _) => {}
            }
            last = whole.end();
        }
        result.push_str(&text[last..]);
        Ok(result)
    }

    /// Applies the split operator.
    fn split_operator(&mut self, left: Value, right: Value, cs: bool) -> R<Value> {
        let (pattern_value, max, options) = match &right {
            Value::Array(array) => {
                let items = array.to_vec();
                let pattern = items.first().cloned().unwrap_or(Value::from(""));
                let max = items.get(1).and_then(int_of).unwrap_or(0);
                let options = items.get(2).map(|v| self.text_of(v)).unwrap_or_default();
                (pattern, max, options)
            }
            other => (other.clone(), 0, String::new()),
        };
        let inputs = match &left {
            Value::Array(array) => array.to_vec(),
            other => vec![other.clone()],
        };
        let mut result = Vec::new();
        for input in &inputs {
            let text = self.text_of(input);
            match &pattern_value {
                Value::ScriptBlock(block) => {
                    let mut current = String::new();
                    let mut count = 0i128;
                    for (index, c) in text.chars().enumerate() {
                        let object = Value::from(c.to_string());
                        let output = self.invoke_script_block_values(
                            block,
                            Some(object),
                            vec![
                                Value::from(text.clone()),
                                Value::Int32(num_traits::AsPrimitive::<i32>::as_(index)),
                            ],
                        )?;
                        let hit = output.last().is_some_and(|v| self.truth(v));
                        if hit && (max <= 0 || count + 1 < max) {
                            result.push(Value::from(std::mem::take(&mut current)));
                            count += 1;
                        } else {
                            current.push(c);
                        }
                    }
                    result.push(Value::from(current));
                }
                other => {
                    let pattern = self.text_of(other);
                    let lower_options = options.to_ascii_lowercase();
                    let simple = lower_options.contains("simplematch");
                    let mut flags = regex_flags_from_options(&options);
                    flags.ignore_case = !cs || lower_options.contains("ignorecase");
                    let regex_text = if simple {
                        fancy_regex::escape(&pattern).into_owned()
                    } else {
                        pattern
                    };
                    let regex = compile_regex(&regex_text, flags)?;
                    result.extend(self.split_text(&text, &regex, max, &lower_options)?);
                }
            }
        }
        Ok(Value::array(result))
    }

    /// Splits the text with the regular expression.
    fn split_text(&mut self, text: &str, regex: &Regex, max: i128, options: &str) -> R<Vec<Value>> {
        let mut parts: Vec<Value> = Vec::new();
        let mut last = 0usize;
        let mut count = 0i128;
        for caps in regex.captures_iter(text) {
            let caps = match caps {
                Ok(caps) => caps,
                Err(error) => {
                    return Err(RuntimeError::runtime(format!(
                        "The regular expression matching failed: {error}"
                    ))
                    .into());
                }
            };
            let Some(whole) = caps.get(0) else { continue };
            if whole.as_str().is_empty() && (whole.start() == 0 || whole.start() >= text.len()) {
                continue;
            }
            if max > 0 && count + 1 >= max {
                break;
            }
            parts.push(Value::from(&text[last..whole.start()]));
            count += 1;
            for index in 1..caps.len() {
                if let Some(group) = caps.get(index) {
                    parts.push(Value::from(group.as_str()));
                }
            }
            last = whole.end();
        }
        parts.push(Value::from(&text[last..]));
        if options.contains("explicitcapture") {
            return Ok(parts);
        }
        Ok(parts)
    }
}

/// Parses the value as a number for the operator.
fn parse_number_for_op(value: &Value) -> Option<Value> {
    match value {
        Value::String(text) => {
            if text.trim().is_empty() {
                return Some(Value::Int32(0));
            }
            parse_number_text(text)
        }
        Value::Enum(e) => i64::try_from(e.value).ok().map(Value::Int64),
        _ => None,
    }
}

/// Parses a [`DateTimeKind`] free helper kept for the format code.
pub(crate) fn kind_of(value: &PsDateTime) -> DateTimeKind {
    value.kind()
}

#[cfg(test)]
mod tests {
    use super::{arithmetic, wildcard_match};
    use crate::value::Value;

    /// Covers the case: wildcards.
    #[test]
    fn wildcards() {
        assert!(wildcard_match("a*", "Alpha", true));
        assert!(!wildcard_match("a*", "Alpha", false));
        assert!(wildcard_match("?lp[g-i]a", "Alpha", true));
        assert!(!wildcard_match("?lp[a-c]a", "Alpha", true));
        assert!(wildcard_match("*", "", true));
        assert!(wildcard_match("a`*b", "a*b", true));
        assert!(!wildcard_match("a`*b", "aXb", true));
        assert!(wildcard_match("[!x]*", "abc", true));
    }

    /// Covers the case: integers promote.
    #[test]
    fn integers_promote() {
        assert_eq!(
            arithmetic('+', &Value::Int32(i32::MAX), &Value::Int32(1)).ok(),
            Some(Value::Double(2_147_483_648.0))
        );
        assert_eq!(
            arithmetic('*', &Value::Int64(i64::MAX), &Value::Int32(2)).ok(),
            Some(Value::Double(i64::MAX as f64 * 2.0))
        );
        assert_eq!(
            arithmetic('/', &Value::Int32(6), &Value::Int32(3)).ok(),
            Some(Value::Int32(2))
        );
        assert_eq!(
            arithmetic('/', &Value::Int32(5), &Value::Int32(2)).ok(),
            Some(Value::Double(2.5))
        );
        assert_eq!(
            arithmetic('%', &Value::Int32(-7), &Value::Int32(3)).ok(),
            Some(Value::Int32(-1))
        );
        assert!(arithmetic('/', &Value::Int32(1), &Value::Int32(0)).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
