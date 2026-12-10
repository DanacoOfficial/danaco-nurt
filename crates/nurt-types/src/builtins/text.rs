// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-types::builtins::text
// Responsibility:   Text functions: slices, removal of a prefix or a suffix, splitting, joining, padding, searching and the default value.
// Dependencies:     nurt_contracts, regex
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Text functions: slices, removal of a prefix or a suffix, splitting,
//! joining, padding, searching and the default value.
//!
//! Positions count characters, not bytes. A `null` argument gives `null`
//! except in `default` and `require`. A function that maps one text to one
//! text keeps the type of its argument: a `path` stays a `path`.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::value::{Regex, Value};

use super::format::to_text_of;
use super::{Args, CallCtx, context, map_text, text_of};
use crate::access::single_value;
use crate::compare::equal;
use crate::errors::{invalid_argument, type_error};
use crate::pattern;

/// Longest text that `repeat_text` builds, in bytes.
const MAX_REPEATED_BYTES: usize = 1_048_576;

/// Calls the text function `name`; `None` when `name` is not one of them.
pub(super) fn call(name: &str, args: &Args, ctx: &CallCtx<'_>) -> Option<Result<Value>> {
    let result = match name {
        "substring" => substring(args),
        "strip_prefix" => strip("strip_prefix", args, false),
        "strip_suffix" => strip("strip_suffix", args, true),
        "replace_first" => replace_first(args),
        "split" => split(args, ctx),
        "join" => join(args),
        "pad_left" => padding("pad_left", args, '>'),
        "pad_right" => padding("pad_right", args, '<'),
        "repeat_text" => repeat_text(args),
        "index_of" => index_of(args),
        "upper_first" => first_letter("upper_first", args, true),
        "lower_first" => first_letter("lower_first", args, false),
        "default" => default_value(args),
        "require" => require(args),
        "glob" => glob(args),
        "regex_escape" => regex_escape(args),
        "regex_replace" => regex_replace(args, ctx),
        "url_encode" => url_encode(args),
        _ => return None,
    };
    Some(result)
}

/// `url_encode(text)`: the text as a part of a URL; every byte but a letter,
/// a digit, `-`, `_`, `.` and `~` is written as `%` and two hexadecimal
/// digits of its UTF-8 form.
fn url_encode(args: &Args) -> Result<Value> {
    args.exactly("url_encode", 1)?;
    let text = match args.get(0) {
        Value::Null => return Ok(Value::Null),
        other => text_of("url_encode", other)?,
    };
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    Ok(Value::Text(encoded))
}

/// Returns the integer argument at the index or a type error.
fn int_arg(function: &str, args: &Args, index: usize) -> Result<i64> {
    match args.get(index) {
        Value::Int(int) => Ok(*int),
        other => Err(type_error(
            &format!("argument {} of `{function}`", index + 1),
            &["int"],
            other,
        )),
    }
}

/// Returns the text of the value, or none when it is null.
fn text_or_null<'v>(function: &str, value: &'v Value) -> Result<Option<&'v str>> {
    match value {
        Value::Null => Ok(None),
        other => text_of(function, other).map(Some),
    }
}

/// `substring(text, start)` and `substring(text, start, length)`: a negative
/// start counts from the end, a negative length stops that many characters
/// before the end.
fn substring(args: &Args) -> Result<Value> {
    args.between("substring", 2, 3)?;
    let start = int_arg("substring", args, 1)?;
    let length = match args.values.get(2) {
        None | Some(Value::Null) => None,
        Some(_) => Some(int_arg("substring", args, 2)?),
    };
    map_text("substring", args.get(0), |text| slice(text, start, length))
}

/// Returns the part of the text that starts at the character index and has the optional length.
fn slice(text: &str, start: i64, length: Option<i64>) -> String {
    let total = i64::try_from(text.chars().count()).unwrap_or(i64::MAX);
    let from = if start < 0 {
        (total + start).max(0)
    } else {
        start.min(total)
    };
    let to = match length {
        None => total,
        Some(length) if length < 0 => (total + length).max(from),
        Some(length) => from.saturating_add(length).min(total),
    };
    let skip = usize::try_from(from).unwrap_or(0);
    let take = usize::try_from(to - from).unwrap_or(0);
    text.chars().skip(skip).take(take).collect()
}

/// A pattern for `strip_prefix` and `strip_suffix`.
enum Pattern {
    /// The text itself.
    Literal(String),
    /// A glob or a regular expression that must match the removed part
    /// entirely.
    Matching(regex::Regex),
}

/// Builds the pattern from the value of the argument.
fn pattern_of(function: &str, value: &Value) -> Result<Pattern> {
    match value {
        Value::Regex(regex) => pattern::build_anchored(regex).map(Pattern::Matching),
        Value::Glob(glob) => glob_regex(function, glob).map(Pattern::Matching),
        other => text_of(function, other).map(|text| Pattern::Literal(text.to_owned())),
    }
}

/// `strip_prefix(text, pattern)` and `strip_suffix(text, pattern)`, with a
/// third argument `true` for the longest match instead of the shortest. The
/// pattern is a text, a `glob(…)` or a regular expression.
fn strip(function: &str, args: &Args, suffix: bool) -> Result<Value> {
    args.between(function, 2, 3)?;
    let longest = match args.values.get(2) {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(other) => {
            return Err(type_error(
                &format!("the third argument of `{function}`"),
                &["bool"],
                other,
            ));
        }
    };
    let pattern = pattern_of(function, args.get(1))?;
    map_text(function, args.get(0), |text| {
        strip_text(text, &pattern, suffix, longest)
    })
}

/// The text without its shortest or longest prefix or suffix that the
/// pattern matches; the text itself when no prefix or suffix matches.
fn strip_text(text: &str, pattern: &Pattern, suffix: bool, longest: bool) -> String {
    let bounds: Vec<usize> = text
        .char_indices()
        .map(|(offset, _)| offset)
        .chain(std::iter::once(text.len()))
        .collect();
    let matches = |bound: usize| {
        let part = if suffix {
            text.get(bound..)
        } else {
            text.get(..bound)
        }
        .unwrap_or_default();
        match pattern {
            Pattern::Literal(literal) => part == literal,
            Pattern::Matching(regex) => regex.is_match(part),
        }
    };
    // The offsets grow from the start of the text. A prefix grows with its
    // offset and a suffix shrinks, so the shortest prefix and the longest
    // suffix are the first offsets that match, and the other two are the last.
    let from_start = suffix == longest;
    let found = if from_start {
        bounds.iter().copied().find(|bound| matches(*bound))
    } else {
        bounds.iter().rev().copied().find(|bound| matches(*bound))
    };
    match found {
        None => text.to_owned(),
        Some(bound) if suffix => text.get(..bound).unwrap_or_default().to_owned(),
        Some(bound) => text.get(bound..).unwrap_or_default().to_owned(),
    }
}

/// The regular expression that matches exactly the texts a glob matches.
fn glob_regex(function: &str, glob: &str) -> Result<regex::Regex> {
    let mut pattern = String::from("(?s)^");
    let mut chars = glob.chars();
    while let Some(c) = chars.next() {
        match c {
            '*' => pattern.push_str(".*"),
            '?' => pattern.push('.'),
            '[' => pattern.push_str(&glob_class(function, glob, &mut chars)?),
            '\\' => pattern.push_str(&regex::escape(&chars.next().unwrap_or('\\').to_string())),
            other => pattern.push_str(&regex::escape(&other.to_string())),
        }
    }
    pattern.push('$');
    regex::Regex::new(&pattern)
        .map_err(|_| invalid_argument(function, &format!("`{glob}` is not a valid glob")))
}

/// The bracket expression of a glob after its `[`, as a regex class.
fn glob_class(function: &str, glob: &str, chars: &mut std::str::Chars<'_>) -> Result<String> {
    let mut class = String::from("[");
    let mut first = true;
    for c in chars.by_ref() {
        match c {
            ']' if !first => {
                class.push(']');
                return Ok(class);
            }
            '!' if first => class.push('^'),
            '[' | '\\' => {
                class.push('\\');
                class.push(c);
            }
            other => class.push(other),
        }
        first = false;
    }
    Err(invalid_argument(
        function,
        &format!("`{glob}` has a `[` without a closing `]`"),
    ))
}

/// `glob(text)`: a glob pattern, for `strip_prefix` and `strip_suffix`.
fn glob(args: &Args) -> Result<Value> {
    args.exactly("glob", 1)?;
    match args.get(0) {
        Value::Null => Ok(Value::Null),
        other => text_of("glob", other).map(|text| Value::Glob(text.to_owned())),
    }
}

/// `regex_escape(text)`: the text with every character that a regular
/// expression reads as syntax written as itself, so that a value is found
/// literally when it is part of a pattern.
fn regex_escape(args: &Args) -> Result<Value> {
    args.exactly("regex_escape", 1)?;
    map_text("regex_escape", args.get(0), regex::escape)
}

/// `regex_replace(text, pattern, replacement)`: every match of the regular
/// expression replaced; `$1` and `${name}` in the replacement are the groups
/// of the match. A pattern given as a text is compiled without flags.
fn regex_replace(args: &Args, ctx: &CallCtx<'_>) -> Result<Value> {
    args.exactly("regex_replace", 3)?;
    let compiled = match args.get(1) {
        Value::Regex(regex) => ctx.regexes.compile(regex)?,
        other => {
            let pattern = text_of("regex_replace", other)?;
            let regex = Regex::new(pattern, "").map_err(|error| {
                Error::new(ErrorCode::Regex, error.to_string()).with_help("regex")
            })?;
            ctx.regexes.compile(&regex)?
        }
    };
    let replacement = text_of("regex_replace", args.get(2))?;
    map_text("regex_replace", args.get(0), |text| {
        compiled.replace_all(text, replacement).into_owned()
    })
}

/// `replace_first(text, from, to)`: replaces the first occurrence only.
fn replace_first(args: &Args) -> Result<Value> {
    args.exactly("replace_first", 3)?;
    let from = text_of("replace_first", args.get(1))?;
    let to = text_of("replace_first", args.get(2))?;
    if from.is_empty() {
        return Err(invalid_argument(
            "replace_first",
            "the text to replace must not be empty",
        ));
    }
    map_text("replace_first", args.get(0), |text| {
        text.replacen(from, to, 1)
    })
}

/// `split(text)` splits at white space; `split(text, separator)` and
/// `split(text, separator, limit)` split at a text or a regular expression
/// into at most `limit` parts; an empty separator gives the characters.
fn split(args: &Args, ctx: &CallCtx<'_>) -> Result<Value> {
    args.between("split", 1, 3)?;
    let Some(text) = text_or_null("split", args.get(0))? else {
        return Ok(Value::Null);
    };
    let limit = match args.values.get(2) {
        None | Some(Value::Null) => usize::MAX,
        Some(Value::Int(limit)) if *limit >= 1 => usize::try_from(*limit).unwrap_or(usize::MAX),
        Some(_) => {
            return Err(invalid_argument(
                "split",
                "the limit is an integer of at least 1",
            ));
        }
    };
    let parts: Vec<&str> = match args.values.get(1) {
        None | Some(Value::Null) => text.split_whitespace().take(limit).collect(),
        Some(Value::Regex(regex)) => ctx.regexes.compile(regex)?.splitn(text, limit).collect(),
        Some(separator) => split_at_text(text, text_of("split", separator)?, limit),
    };
    Ok(Value::List(
        parts
            .into_iter()
            .map(|part| Value::Text(part.to_owned()))
            .collect(),
    ))
}

/// Splits the text at the separator into at most the given number of parts.
fn split_at_text<'t>(text: &'t str, separator: &str, limit: usize) -> Vec<&'t str> {
    if !separator.is_empty() {
        return text.splitn(limit, separator).collect();
    }
    let offsets: Vec<usize> = text.char_indices().map(|(offset, _)| offset).collect();
    let mut parts: Vec<&str> = offsets
        .iter()
        .enumerate()
        .map(|(index, start)| {
            let end = offsets.get(index + 1).copied().unwrap_or(text.len());
            text.get(*start..end).unwrap_or_default()
        })
        .collect();
    if parts.len() > limit {
        let rest = offsets.get(limit - 1).copied().unwrap_or(0);
        parts.truncate(limit - 1);
        parts.push(text.get(rest..).unwrap_or_default());
    }
    parts
}

/// `join(list)` and `join(list, separator)`: the items written as text and
/// joined; `null` items are empty.
fn join(args: &Args) -> Result<Value> {
    args.between("join", 1, 2)?;
    let separator = match args.values.get(1) {
        None | Some(Value::Null) => "",
        Some(value) => text_of("join", value)?,
    };
    match args.get(0) {
        Value::Null => Ok(Value::Null),
        Value::List(items) => items
            .iter()
            .map(|item| to_text_of("join", item))
            .collect::<Result<Vec<String>>>()
            .map(|parts| Value::Text(parts.join(separator))),
        other => Err(type_error(&context("join"), &["list"], other)),
    }
}

/// The character of a fill: a text of one character.
fn fill_of(function: &str, value: &Value) -> Result<char> {
    let text = text_of(function, value)?;
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(fill), None) => Ok(fill),
        _ => Err(invalid_argument(
            function,
            "the fill is a text of one character",
        )),
    }
}

/// `pad_left(text, width)` and `pad_left(text, width, fill)`, and the same
/// for `pad_right`. An integer or a number is written as text first.
fn padding(function: &str, args: &Args, align: char) -> Result<Value> {
    args.between(function, 2, 3)?;
    let width = usize::try_from(int_arg(function, args, 1)?)
        .map_err(|_| invalid_argument(function, "the width is not negative"))?;
    let fill = match args.values.get(2) {
        None => ' ',
        Some(value) => fill_of(function, value)?,
    };
    let value = match single_value(args.get(0).clone()) {
        Value::Int(int) => Value::Text(int.to_string()),
        Value::Number(float) => Value::Text(float.to_string()),
        other => other,
    };
    map_text(function, &value, |text| pad(text, width, fill, align))
}

/// The text widened to `width` characters with `fill`, aligned `<` left, `>`
/// right or `^` in the middle.
pub(super) fn pad(text: &str, width: usize, fill: char, align: char) -> String {
    let count = text.chars().count();
    if count >= width {
        return text.to_owned();
    }
    let gap = width - count;
    let (before, after) = match align {
        '>' => (gap, 0),
        '^' => (gap / 2, gap - gap / 2),
        _ => (0, gap),
    };
    let mut out = String::with_capacity(text.len() + gap);
    out.extend(std::iter::repeat_n(fill, before));
    out.push_str(text);
    out.extend(std::iter::repeat_n(fill, after));
    out
}

/// `repeat_text(text, count)`: the text written `count` times.
fn repeat_text(args: &Args) -> Result<Value> {
    args.exactly("repeat_text", 2)?;
    let count = usize::try_from(int_arg("repeat_text", args, 1)?)
        .map_err(|_| invalid_argument("repeat_text", "the count is not negative"))?;
    let too_long = text_or_null("repeat_text", args.get(0))?
        .is_some_and(|text| text.len().saturating_mul(count) > MAX_REPEATED_BYTES);
    if too_long {
        return Err(invalid_argument(
            "repeat_text",
            "the result is longer than 1 MiB",
        ));
    }
    map_text("repeat_text", args.get(0), |text| text.repeat(count))
}

/// `index_of(text, needle)` and `index_of(list, item)`: the position of the
/// first occurrence, counted in characters or items, or `-1`.
fn index_of(args: &Args) -> Result<Value> {
    args.exactly("index_of", 2)?;
    let found = match args.get(0) {
        Value::Null => return Ok(Value::Null),
        Value::List(items) => items.iter().position(|item| equal(item, args.get(1))),
        haystack => {
            let text = text_of("index_of", haystack)?;
            let needle = text_of("index_of", args.get(1))?;
            text.find(needle)
                .map(|offset| text.get(..offset).unwrap_or_default().chars().count())
        }
    };
    Ok(Value::Int(found.map_or(-1, |index| {
        i64::try_from(index).unwrap_or(i64::MAX)
    })))
}

/// `upper_first(text)` and `lower_first(text)`: the first letter changed.
fn first_letter(function: &str, args: &Args, upper: bool) -> Result<Value> {
    args.exactly(function, 1)?;
    map_text(function, args.get(0), |text| change_first(text, upper))
}

/// Changes the case of the first character of the text.
fn change_first(text: &str, upper: bool) -> String {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let changed: String = if upper {
        first.to_uppercase().collect()
    } else {
        first.to_lowercase().collect()
    };
    changed + chars.as_str()
}

/// Whether a value stands for nothing: `null`, an empty text, an empty list.
fn is_blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::List(items) => items.is_empty(),
        other => other.as_str().is_some_and(str::is_empty),
    }
}

/// `default(value, fallback)`: the fallback for a blank value.
fn default_value(args: &Args) -> Result<Value> {
    args.exactly("default", 2)?;
    let value = single_value(args.get(0).clone());
    Ok(if is_blank(&value) {
        args.get(1).clone()
    } else {
        value
    })
}

/// `require(value, message)`: the value, or an error with the message when
/// the value is blank.
fn require(args: &Args) -> Result<Value> {
    args.exactly("require", 2)?;
    let message = text_of("require", args.get(1))?;
    let value = single_value(args.get(0).clone());
    if is_blank(&value) {
        return Err(
            Error::new(ErrorCode::InvalidValue, message.to_owned()).with_problem("required_value")
        );
    }
    Ok(value)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
