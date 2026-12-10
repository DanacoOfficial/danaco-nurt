// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-doc::formats::json::render
// Responsibility:   Text of new values in the style of the surrounding document.
// Dependencies:     indexmap, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Text of new values in the style of the surrounding document.

use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::value::Value;

use super::layout::Style;
use super::lexeme;
use crate::value::{to_document_value, value_type};

/// Value lowered to JSON: scalars are finished lexemes.
enum Json {
    Lexeme(String),
    Map(Vec<(String, Json)>),
    List(Vec<Json>),
}

/// Writes `value` as JSON text.
///
/// `indent` is the indentation of the line the value starts on; nested
/// entries of non-empty maps and lists go on their own lines indented by one
/// more unit when `multiline` is set, and on one line otherwise.
///
/// # Errors
///
/// `E_INVALID_VALUE` when a number has no JSON form (a non-finite number or
/// a decimal text outside the JSON number grammar) and for bytes. Values of
/// the language that documents store as text, numbers or maps (paths,
/// durations, sizes, records) are converted first, as for every format.
pub(crate) fn render(
    value: &Value,
    indent: &str,
    style: &Style,
    multiline: bool,
) -> Result<String, Error> {
    let json = lower(&to_document_value(value.clone()))?;
    let mut out = String::new();
    write(&json, indent, style, multiline, &mut out);
    Ok(out)
}

/// Text of an object member: quoted name, separator and value.
pub(crate) fn render_member(
    key: &str,
    value: &Value,
    indent: &str,
    style: &Style,
    multiline: bool,
) -> Result<String, Error> {
    Ok(format!(
        "{}{}{}",
        lexeme::quote(key),
        style.colon,
        render(value, indent, style, multiline)?
    ))
}

/// Lowers the value into a JSON value.
fn lower(value: &Value) -> Result<Json, Error> {
    Ok(match value {
        Value::Null => Json::Lexeme("null".to_owned()),
        Value::Bool(flag) => Json::Lexeme(flag.to_string()),
        Value::Int(number) => Json::Lexeme(number.to_string()),
        Value::BigInt(text) | Value::Decimal(text) => Json::Lexeme(number_lexeme(text)?),
        Value::Number(number) if number.is_finite() => Json::Lexeme(lexeme::format_f64(*number)),
        Value::Number(number) => return Err(not_a_number(&number.to_string())),
        Value::Text(text) => Json::Lexeme(lexeme::quote(text)),
        Value::List(items) => Json::List(items.iter().map(lower).collect::<Result<_, _>>()?),
        Value::Map(fields) => Json::Map(
            fields
                .iter()
                .map(|(key, item)| Ok((key.clone(), lower(item)?)))
                .collect::<Result<_, Error>>()?,
        ),
        Value::Date(date) => Json::Lexeme(lexeme::quote(&date.text)),
        other => return Err(no_json_form(other)),
    })
}

/// Builds the error of a value that has no JSON form.
fn no_json_form(value: &Value) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!(
            "a {} value has no JSON form; pass text, a number, a boolean, null, a list or a map",
            value_type(value)
        ),
    )
}

/// Returns the lexeme of the number text, after validating it.
fn number_lexeme(text: &str) -> Result<String, Error> {
    lexeme::validate_number(text).map_err(|_| not_a_number(text))?;
    Ok(text.to_owned())
}

/// Builds the error of a text that is not a number.
fn not_a_number(text: &str) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!("'{text}' has no JSON number form; pass a finite decimal number or a text value"),
    )
}

/// Writes the JSON value.
fn write(json: &Json, indent: &str, style: &Style, multiline: bool, out: &mut String) {
    match json {
        Json::Lexeme(text) => out.push_str(text),
        Json::Map(fields) if fields.is_empty() => out.push_str("{}"),
        Json::List(items) if items.is_empty() => out.push_str("[]"),
        Json::Map(fields) => {
            let entries = fields.iter().map(|(key, item)| (Some(key.as_str()), item));
            write_container(('{', '}'), entries, indent, style, multiline, out);
        }
        Json::List(items) => {
            let entries = items.iter().map(|item| (None, item));
            write_container(('[', ']'), entries, indent, style, multiline, out);
        }
    }
}

/// Writes a container with its entries.
fn write_container<'j>(
    (open, close): (char, char),
    entries: impl Iterator<Item = (Option<&'j str>, &'j Json)>,
    indent: &str,
    style: &Style,
    multiline: bool,
    out: &mut String,
) {
    let inner = format!("{indent}{}", style.indent_unit);
    out.push(open);
    if !multiline {
        out.push_str(&style.bracket_space);
    }
    for (position, (key, item)) in entries.enumerate() {
        if position > 0 {
            out.push(',');
            if !multiline {
                out.push_str(&style.comma_space);
            }
        }
        if multiline {
            out.push_str(style.eol);
            out.push_str(&inner);
        }
        if let Some(key) = key {
            out.push_str(&lexeme::quote(key));
            out.push_str(&style.colon);
        }
        write(item, &inner, style, multiline, out);
    }
    if multiline {
        if style.trailing_comma {
            out.push(',');
        }
        out.push_str(style.eol);
        out.push_str(indent);
    } else {
        out.push_str(&style.bracket_space);
    }
    out.push(close);
}

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;

    use super::*;

    /// Creates the style for the tests.
    fn style(trailing_comma: bool) -> Style {
        Style {
            indent_unit: "  ".to_owned(),
            eol: "\n",
            colon: ": ".to_owned(),
            comma_space: " ".to_owned(),
            bracket_space: String::new(),
            trailing_comma,
        }
    }

    /// Creates the sample value for the tests.
    fn sample() -> Value {
        let mut fields = IndexMap::new();
        fields.insert("a".to_owned(), Value::Int(1));
        fields.insert(
            "b".to_owned(),
            Value::List(vec![Value::Bool(true), Value::Null]),
        );
        fields.insert("c".to_owned(), Value::Map(IndexMap::new()));
        Value::Map(fields)
    }

    /// Covers the case: renders nested values on separate lines.
    #[test]
    fn renders_nested_values_on_separate_lines() {
        let text = render(&sample(), "  ", &style(false), true).unwrap();
        assert_eq!(
            text,
            "{\n    \"a\": 1,\n    \"b\": [\n      true,\n      null\n    ],\n    \"c\": {}\n  }"
        );
    }

    /// Covers the case: renders nested values on one line.
    #[test]
    fn renders_nested_values_on_one_line() {
        let text = render(&sample(), "", &style(false), false).unwrap();
        assert_eq!(text, "{\"a\": 1, \"b\": [true, null], \"c\": {}}");
    }

    /// Covers the case: adds trailing commas in trailing comma style.
    #[test]
    fn adds_trailing_commas_in_trailing_comma_style() {
        let value = Value::List(vec![Value::Int(1)]);
        assert_eq!(
            render(&value, "", &style(true), true).unwrap(),
            "[\n  1,\n]"
        );
    }

    /// Covers the case: keeps decimal lexemes and rejects non json numbers.
    #[test]
    fn keeps_decimal_lexemes_and_rejects_non_json_numbers() {
        assert_eq!(
            render(&Value::Decimal("1.10".to_owned()), "", &style(false), false).unwrap(),
            "1.10"
        );
        assert_eq!(
            render(&Value::Number(0.5), "", &style(false), false).unwrap(),
            "0.5"
        );
        let error =
            render(&Value::Decimal("0x1F".to_owned()), "", &style(false), false).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
    }

    /// Covers the case: writes language values as document values.
    #[test]
    fn writes_language_values_as_document_values() {
        let duration = Value::Duration(nurt_contracts::value::Duration::from_millis(1500));
        assert_eq!(
            render(&duration, "", &style(false), false).unwrap(),
            "\"1500ms\""
        );
        let path = Value::List(vec![Value::Path("src/main.rs".to_owned())]);
        assert_eq!(
            render(&path, "", &style(false), false).unwrap(),
            "[\"src/main.rs\"]"
        );
        let bytes = Value::Bytes(nurt_contracts::value::Bytes::from(vec![1_u8, 2]));
        assert_eq!(
            render(&bytes, "", &style(false), false).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
