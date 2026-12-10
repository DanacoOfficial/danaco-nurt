// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-types::builtins::format
// Responsibility:   Values written as text: `to_text` and `format` with its templates.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Values written as text: `to_text` and `format` with its templates.
//!
//! A template holds `{}` for the next argument, `{n}` for argument `n`
//! counted from 0, and `{:spec}` or `{n:spec}` for a layout. `{{` and `}}`
//! are the braces themselves. A layout is, in this order: an optional fill
//! character and an alignment (`<`, `>` or `^`), `0` for zero padding of a
//! number, a width, `.` and a precision, and a type. The precision is the
//! number of fraction digits of a number and the longest length of a text;
//! the types `x`, `X`, `o` and `b` write an integer in base 16, 8 and 2.
//!
//! An argument is one value: a list with one record with one field is that
//! field, and a list of another length is an error. `null` is empty text.

use nurt_contracts::error::Result;
use nurt_contracts::value::Value;

use super::text::pad;
use super::{Args, context, text_of};
use crate::access::single_value;
use crate::display::display_short;
use crate::errors::{invalid_argument, type_error};

/// Calls the function `name` of this module; `None` when it is not one of
/// them.
pub(super) fn call(name: &str, args: &Args) -> Option<Result<Value>> {
    match name {
        "to_text" | "text" => Some(to_text(args)),
        "format" => Some(format_text(args)),
        _ => None,
    }
}

/// `to_text(value)`: the text of a single value; `null` stays `null`.
fn to_text(args: &Args) -> Result<Value> {
    args.exactly("to_text", 1)?;
    match single_value(args.get(0).clone()) {
        Value::Null => Ok(Value::Null),
        value => scalar_text("to_text", &value).map(Value::Text),
    }
}

/// The text of a value that is one value; a list, a map and a record are
/// several.
fn scalar_text(function: &str, value: &Value) -> Result<String> {
    let single = crate::access::single_item(value.clone());
    match &single {
        Value::List(_) | Value::Map(_) | Value::Record(_) => {
            Err(type_error(&context(function), &["a single value"], value))
        }
        other => Ok(display_short(other)),
    }
}

/// The text of an argument of a function that joins values: `null` is empty.
pub(super) fn to_text_of(function: &str, value: &Value) -> Result<String> {
    match single_value(value.clone()) {
        Value::Null => Ok(String::new()),
        single => scalar_text(function, &single),
    }
}

/// `format(template, argument…)`.
fn format_text(args: &Args) -> Result<Value> {
    args.at_least("format", 1)?;
    let template = match args.get(0) {
        Value::Null => return Ok(Value::Null),
        other => text_of("format", other)?,
    };
    let values = args.values.get(1..).unwrap_or_default();
    render(template, values).map(Value::Text)
}

/// Renders the template with the values.
fn render(template: &str, values: &[Value]) -> Result<String> {
    let mut out = String::new();
    let mut next = 0_usize;
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let field = read_field(&mut chars)?;
                out.push_str(&placeholder(&field, values, &mut next)?);
            }
            '}' => {
                return Err(invalid_argument(
                    "format",
                    "a `}` has no `{` before it; write `}}` for the brace itself",
                ));
            }
            other => out.push(other),
        }
    }
    Ok(out)
}

/// The text of a placeholder after its `{`, without the closing `}`.
fn read_field(chars: &mut impl Iterator<Item = char>) -> Result<String> {
    let mut field = String::new();
    for c in chars {
        if c == '}' {
            return Ok(field);
        }
        field.push(c);
    }
    Err(invalid_argument(
        "format",
        "a `{` has no `}` after it; write `{{` for the brace itself",
    ))
}

/// The text of the placeholder `field`: `n`, `:spec` or `n:spec`.
fn placeholder(field: &str, values: &[Value], next: &mut usize) -> Result<String> {
    let (number, layout) = field.split_once(':').unwrap_or((field, ""));
    let index = if number.is_empty() {
        let index = *next;
        *next += 1;
        index
    } else {
        number.parse::<usize>().map_err(|_| {
            invalid_argument("format", &format!("`{number}` is not an argument number"))
        })?
    };
    let value = values.get(index).ok_or_else(|| {
        invalid_argument(
            "format",
            &format!(
                "the template uses argument {index}, and {} are given",
                values.len()
            ),
        )
    })?;
    apply(&single_value(value.clone()), &Layout::parse(layout)?)
}

/// The layout of a placeholder.
struct Layout {
    fill: char,
    align: Option<char>,
    zero: bool,
    width: usize,
    precision: Option<usize>,
    kind: Option<char>,
}

impl Layout {
    /// Parses the format specification.
    fn parse(spec: &str) -> Result<Self> {
        let chars: Vec<char> = spec.chars().collect();
        let mut at = 0;
        let (mut fill, mut align) = (' ', None);
        match (chars.first(), chars.get(1)) {
            (Some(fill_char), Some(align_char)) if is_align(*align_char) => {
                fill = *fill_char;
                align = Some(*align_char);
                at = 2;
            }
            (Some(align_char), _) if is_align(*align_char) => {
                align = Some(*align_char);
                at = 1;
            }
            _ => {}
        }
        let zero = chars.get(at) == Some(&'0');
        if zero {
            at += 1;
        }
        let (width, after_width) = digits(&chars, at);
        at = after_width;
        let precision = if chars.get(at) == Some(&'.') {
            let (precision, after) = digits(&chars, at + 1);
            at = after;
            Some(precision)
        } else {
            None
        };
        let kind = match chars.get(at..) {
            None | Some([]) => None,
            Some([kind]) if matches!(kind, 'x' | 'X' | 'o' | 'b') => Some(*kind),
            Some(_) => {
                return Err(invalid_argument(
                    "format",
                    &format!("`{spec}` is not a layout of a placeholder"),
                ));
            }
        };
        Ok(Self {
            fill,
            align,
            zero,
            width,
            precision,
            kind,
        })
    }
}

/// Reports whether the character is an alignment marker.
fn is_align(c: char) -> bool {
    matches!(c, '<' | '>' | '^')
}

/// The number written by the digits from `from`, and the position after them.
fn digits(chars: &[char], from: usize) -> (usize, usize) {
    let mut at = from;
    let mut number = 0_usize;
    while let Some(digit) = chars.get(at).and_then(|c| c.to_digit(10)) {
        number = number.saturating_mul(10).saturating_add(digit as usize);
        at += 1;
    }
    (number, at)
}

/// The value written as the layout says.
fn apply(value: &Value, layout: &Layout) -> Result<String> {
    let numeric = matches!(value, Value::Int(_) | Value::Number(_));
    let body = layout_body(value, layout)?;
    if layout.zero && numeric {
        let (sign, digits) = match body.strip_prefix('-') {
            Some(rest) => ("-", rest),
            None => ("", body.as_str()),
        };
        let width = layout.width.saturating_sub(sign.len());
        return Ok(format!("{sign}{}", pad(digits, width, '0', '>')));
    }
    let align = layout.align.unwrap_or(if numeric { '>' } else { '<' });
    Ok(pad(&body, layout.width, layout.fill, align))
}

/// The text of a value before it is padded: a number with its precision, an
/// integer in its base, any other value as text cut to its precision.
fn layout_body(value: &Value, layout: &Layout) -> Result<String> {
    match (value, layout.kind) {
        (Value::Null, _) => Ok(String::new()),
        (Value::Int(int), Some(kind)) => Ok(in_base(*int, kind)),
        (other, Some(_)) => Err(type_error(
            "a layout with a type of `format`",
            &["int"],
            other,
        )),
        (Value::Number(float), None) => Ok(match layout.precision {
            Some(digits) => format!("{float:.digits$}"),
            None => display_short(value),
        }),
        (other, None) => {
            let text = scalar_text("format", other)?;
            Ok(match layout.precision {
                Some(longest) if other.as_str().is_some() => text.chars().take(longest).collect(),
                _ => text,
            })
        }
    }
}

/// Formats the integer in the base given by the kind.
fn in_base(int: i64, kind: char) -> String {
    let magnitude = int.unsigned_abs();
    let digits = match kind {
        'x' => format!("{magnitude:x}"),
        'X' => format!("{magnitude:X}"),
        'o' => format!("{magnitude:o}"),
        _ => format!("{magnitude:b}"),
    };
    if int < 0 {
        format!("-{digits}")
    } else {
        digits
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
