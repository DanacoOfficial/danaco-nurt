// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::regex
// Responsibility:   System.Text.RegularExpressions on the fancy-regex engine.
// Dependencies:     nurt-ps-runtime, fancy-regex, parking_lot
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.Text.RegularExpressions`: `Regex`, `Match`, `Group`, `Capture`
//! and the collections.
//!
//! The .NET pattern syntax is translated to the syntax of `fancy-regex`
//! ([`translate`]). Not supported: `RegexOptions.RightToLeft`, balancing
//! groups, character class subtraction, `\G` and the Unicode block names
//! of `\p{IsGreek}`. Positions a script sees are UTF-16 indexes.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{Value, arg};
use parking_lot::Mutex;

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make};
use crate::enums::REGEX_OPTIONS;
use crate::util::{arg_null, arg_range, enum_arg, plain_i128, text_arg, to_i64, to_usize};

/// Builds the error that reports an unsupported construct.
fn unsupported(what: &str) -> RuntimeError {
    RuntimeError::new(
        "System.ArgumentException",
        format!("Regular expression construct is not supported by Danaco Nurt: {what}."),
    )
}

/// Builds the error that reports a failure to parse the pattern.
fn parse_error(pattern: &str, detail: &str) -> RuntimeError {
    RuntimeError::new(
        "System.ArgumentException",
        format!("Invalid pattern '{pattern}' at offset 0. {detail}"),
    )
    .with_id("RegexParseException")
}

/// Collects characters from `start` up to the first one listed in `stops`.
///
/// Returns the collected text and the position of the stop character, or the
/// length of `chars` when none is found.
fn take_until(chars: &[char], start: usize, stops: &[char]) -> (String, usize) {
    let mut text = String::new();
    let mut at = start;
    while let Some(&c) = chars.get(at)
        && !stops.contains(&c)
    {
        text.push(c);
        at += 1;
    }
    (text, at)
}

/// Returns whether the characters at the position form a quantifier.
fn is_quantifier(chars: &[char], at: usize) -> bool {
    let mut j = at + 1;
    let mut digits = 0;
    while chars.get(j).is_some_and(char::is_ascii_digit) {
        j += 1;
        digits += 1;
    }
    if digits == 0 {
        return false;
    }
    if chars.get(j) == Some(&'}') {
        return true;
    }
    if chars.get(j) == Some(&',') {
        j += 1;
        while chars.get(j).is_some_and(char::is_ascii_digit) {
            j += 1;
        }
        return chars.get(j) == Some(&'}');
    }
    false
}

/// Translates a .NET pattern to `fancy-regex` syntax.
///
/// # Errors
///
/// `System.ArgumentException` for a construct that is not supported.
pub(crate) fn translate(pattern: &str, options: i128) -> Result<String, RuntimeError> {
    if options & 64 != 0 {
        return Err(unsupported("RegexOptions.RightToLeft"));
    }
    let chars: Vec<char> = pattern.chars().collect();
    let explicit = options & 4 != 0;
    let multiline = options & 2 != 0;
    let mut out = String::with_capacity(pattern.len() + 8);
    let mut flags = String::new();
    if options & 1 != 0 {
        flags.push('i');
    }
    if multiline {
        flags.push('m');
    }
    if options & 16 != 0 {
        flags.push('s');
    }
    if options & 32 != 0 {
        flags.push('x');
    }
    if !flags.is_empty() {
        out.push_str(&format!("(?{flags})"));
    }
    let mut in_class = false;
    let mut i = 0usize;
    while let Some(&c) = chars.get(i) {
        if c == '\\' {
            let Some(&next) = chars.get(i + 1) else {
                return Err(parse_error(pattern, "Illegal \\ at end of pattern."));
            };
            i += 2;
            match next {
                'Z' if !in_class => out.push_str("(?=\\n?\\z)"),
                'G' => return Err(unsupported("\\G")),
                'e' => out.push_str("\\x1B"),
                'a' => out.push_str("\\x07"),
                'u' => {
                    let hex: String = chars
                        .get(i..chars.len().min(i + 4))
                        .unwrap_or_default()
                        .iter()
                        .collect();
                    if hex.len() != 4 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return Err(parse_error(pattern, "Insufficient hexadecimal digits."));
                    }
                    out.push_str(&format!("\\x{{{hex}}}"));
                    i += 4;
                }
                'c' => {
                    let Some(&letter) = chars.get(i) else {
                        return Err(parse_error(pattern, "Missing control character."));
                    };
                    let code = (letter.to_ascii_uppercase() as u32) & 0x1f;
                    out.push_str(&format!("\\x{{{code:02X}}}"));
                    i += 1;
                }
                'k' if !in_class => {
                    let close = match chars.get(i) {
                        Some('<') => '>',
                        Some('\'') => '\'',
                        _ => {
                            return Err(parse_error(
                                pattern,
                                "Malformed \\k<...> named back reference.",
                            ));
                        }
                    };
                    let (name, j) = take_until(&chars, i + 1, &[close]);
                    out.push_str(&format!("\\k<{name}>"));
                    i = j + 1;
                }
                'p' | 'P' => {
                    out.push('\\');
                    out.push(next);
                    if chars.get(i) == Some(&'{') {
                        let mut j = i;
                        let mut body = String::new();
                        while let Some(&bc) = chars.get(j) {
                            body.push(bc);
                            if bc == '}' {
                                break;
                            }
                            j += 1;
                        }
                        if body.starts_with("{Is") {
                            return Err(unsupported("Unicode block names (\\p{IsXxx})"));
                        }
                        out.push_str(&body);
                        i = j + 1;
                    }
                }
                '0' => out.push_str("\\x00"),
                other if other.is_ascii_alphanumeric() => {
                    if "dDsSwWbBnrtfvzAxXpP123456789".contains(other) {
                        out.push('\\');
                        out.push(other);
                    } else {
                        return Err(parse_error(
                            pattern,
                            &format!("Unrecognized escape sequence \\{other}."),
                        ));
                    }
                }
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
            continue;
        }
        if in_class {
            match c {
                ']' => {
                    in_class = false;
                    out.push(']');
                }
                '[' => out.push_str("\\["),
                '&' => out.push_str("\\&"),
                '~' => out.push_str("\\~"),
                '-' if chars.get(i + 1) == Some(&'[') => {
                    return Err(unsupported("character class subtraction"));
                }
                other => out.push(other),
            }
            i += 1;
            continue;
        }
        match c {
            '[' => {
                in_class = true;
                out.push('[');
                i += 1;
                if chars.get(i) == Some(&'^') {
                    out.push('^');
                    i += 1;
                }
                if chars.get(i) == Some(&']') {
                    out.push_str("\\]");
                    i += 1;
                }
            }
            '(' => {
                if chars.get(i + 1) == Some(&'?') {
                    let rest = chars.get(i + 2..).unwrap_or_default();
                    match rest.first() {
                        Some('#') => {
                            let (_, j) = take_until(&chars, i + 2, &[')']);
                            i = j + 1;
                            continue;
                        }
                        Some('\'') => {
                            let (name, j) = take_until(&chars, i + 3, &['\'']);
                            out.push_str(&format!("(?<{name}>"));
                            i = j + 1;
                            continue;
                        }
                        Some('<') if !matches!(rest.get(1), Some('=') | Some('!')) => {
                            let (name, j) = take_until(&chars, i + 3, &['>']);
                            if name.contains('-') {
                                return Err(unsupported("balancing groups"));
                            }
                            out.push_str(&format!("(?<{name}>"));
                            i = j + 1;
                            continue;
                        }
                        Some(f) if f.is_ascii_alphabetic() || *f == '-' => {
                            let (spec, j) = take_until(&chars, i + 2, &[')', ':']);
                            let cleaned: String = spec.chars().filter(|ch| *ch != 'n').collect();
                            let terminator = chars.get(j).copied().unwrap_or(')');
                            if terminator == ')' {
                                if !cleaned.is_empty() && cleaned != "-" {
                                    out.push_str(&format!("(?{cleaned})"));
                                }
                            } else if cleaned.is_empty() || cleaned == "-" {
                                out.push_str("(?:");
                            } else {
                                out.push_str(&format!("(?{cleaned}:"));
                            }
                            i = j + 1;
                            continue;
                        }
                        _ => out.push('('),
                    }
                    i += 1;
                    continue;
                }
                if explicit {
                    out.push_str("(?:");
                } else {
                    out.push('(');
                }
                i += 1;
            }
            '$' => {
                if multiline {
                    out.push('$');
                } else {
                    out.push_str("(?=\\n?\\z)");
                }
                i += 1;
            }
            '{' => {
                if is_quantifier(&chars, i) {
                    out.push('{');
                } else {
                    out.push_str("\\{");
                }
                i += 1;
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    Ok(out)
}

/// A compiled pattern.
pub(crate) struct RegexData {
    regex: fancy_regex::Regex,
    pattern: String,
    options: i128,
    order: Vec<usize>,
    names: Vec<String>,
}

static CACHE: LazyLock<Mutex<HashMap<(String, i128), Arc<RegexData>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Compiles the pattern with the options and returns the cached expression.
fn compile(pattern: &str, options: i128) -> Result<Arc<RegexData>, RuntimeError> {
    let key = (pattern.to_owned(), options);
    if let Some(found) = CACHE.lock().get(&key) {
        return Ok(found.clone());
    }
    let translated = translate(pattern, options)?;
    let regex =
        fancy_regex::Regex::new(&translated).map_err(|e| parse_error(pattern, &e.to_string()))?;
    let fancy_names: Vec<Option<String>> = regex
        .capture_names()
        .map(|n| n.map(str::to_owned))
        .collect();
    let mut order: Vec<usize> = vec![0];
    let mut names: Vec<String> = vec!["0".to_owned()];
    let mut number = 1;
    for (index, name) in fancy_names.iter().enumerate().skip(1) {
        if name.is_none() {
            order.push(index);
            names.push(number.to_string());
            number += 1;
        }
    }
    for (index, name) in fancy_names.iter().enumerate().skip(1) {
        if let Some(n) = name {
            order.push(index);
            names.push(n.clone());
        }
    }
    let data = Arc::new(RegexData {
        regex,
        pattern: pattern.to_owned(),
        options,
        order,
        names,
    });
    CACHE.lock().insert(key, data.clone());
    Ok(data)
}

#[derive(Clone)]
struct GroupInfo {
    name: String,
    success: bool,
    index: usize,
    length: usize,
    value: String,
}

/// State of a `Match`.
pub(crate) struct MatchData {
    regex: Arc<RegexData>,
    input: Arc<str>,
    groups: Vec<GroupInfo>,
    next_byte: usize,
}

/// Converts the byte offset in the text into an offset in UTF-16 units.
fn utf16_index(text: &str, byte: usize) -> usize {
    text[..byte].encode_utf16().count()
}

/// Converts the offset in UTF-16 units into a byte offset in the text.
fn byte_of_utf16(text: &str, index: usize) -> Option<usize> {
    let mut count = 0usize;
    for (byte, ch) in text.char_indices() {
        if count >= index {
            return Some(byte);
        }
        count += ch.len_utf16();
    }
    if count >= index {
        Some(text.len())
    } else {
        None
    }
}

/// Builds the error that reports that the match timed out.
fn timeout() -> RuntimeError {
    RuntimeError::new(
        "System.Text.RegularExpressions.RegexMatchTimeoutException",
        "The Regex engine has timed out while trying to match a pattern to an input string.",
    )
}

/// Finds the first match of the expression in the input from the start offset.
fn find_from(
    regex: &Arc<RegexData>,
    input: &Arc<str>,
    start: usize,
) -> Result<Option<MatchData>, RuntimeError> {
    if start > input.len() {
        return Ok(None);
    }
    let caps = match regex.regex.captures_from_pos(input.as_ref(), start) {
        Ok(Some(c)) => c,
        Ok(None) => return Ok(None),
        Err(_) => return Err(timeout()),
    };
    let mut groups = Vec::with_capacity(regex.order.len());
    for (net_index, fancy_index) in regex.order.iter().enumerate() {
        let name = regex.names.get(net_index).cloned().unwrap_or_default();
        match caps.get(*fancy_index) {
            Some(m) => groups.push(GroupInfo {
                name,
                success: true,
                index: utf16_index(input, m.start()),
                length: m.as_str().encode_utf16().count(),
                value: m.as_str().to_owned(),
            }),
            None => groups.push(GroupInfo {
                name,
                success: false,
                index: 0,
                length: 0,
                value: String::new(),
            }),
        }
    }
    let whole = caps
        .get(0)
        .map(|m| (m.start(), m.end()))
        .unwrap_or((start, start));
    let next_byte = if whole.0 == whole.1 {
        match input[whole.1..].chars().next() {
            Some(ch) => whole.1 + ch.len_utf8(),
            None => input.len() + 1,
        }
    } else {
        whole.1
    };
    Ok(Some(MatchData {
        regex: regex.clone(),
        input: input.clone(),
        groups,
        next_byte,
    }))
}

const MATCH: &str = "System.Text.RegularExpressions.Match";
const GROUP: &str = "System.Text.RegularExpressions.Group";
const CAPTURE: &str = "System.Text.RegularExpressions.Capture";

/// Builds the match value.
fn match_value(data: MatchData) -> ValueResult {
    make(MATCH, data)
}

/// Builds the match value for a failed match.
fn failed_match(regex: &Arc<RegexData>, input: &Arc<str>) -> ValueResult {
    let groups = regex
        .names
        .iter()
        .map(|name| empty_group(name))
        .collect::<Vec<_>>();
    match_value(MatchData {
        regex: regex.clone(),
        input: input.clone(),
        groups,
        next_byte: input.len() + 1,
    })
}

/// State of a `Group` or `Capture`.
pub(crate) struct GroupData(GroupInfo);

/// Builds the group value of the type.
fn group_value(info: &GroupInfo, type_name: &str) -> ValueResult {
    make(type_name, GroupData(info.clone()))
}

/// State of a collection of matches, groups or captures.
pub(crate) struct ListData {
    items: Vec<Value>,
    names: Vec<String>,
}

/// Builds the list value of the type with the items and the names.
fn list_value(type_name: &str, items: Vec<Value>, names: Vec<String>) -> ValueResult {
    make(type_name, ListData { items, names })
}

/// Returns all matches of the expression in the input from the start offset.
fn all_matches(
    regex: &Arc<RegexData>,
    input: &Arc<str>,
    start: usize,
) -> Result<Vec<MatchData>, RuntimeError> {
    let mut found = Vec::new();
    let mut pos = start;
    while let Some(m) = find_from(regex, input, pos)? {
        pos = m.next_byte;
        found.push(m);
        if pos > input.len() {
            break;
        }
    }
    Ok(found)
}

/// Expands the replacement pattern with the groups of the match.
fn expand(replacement: &str, m: &MatchData) -> String {
    let chars: Vec<char> = replacement.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    let Some(whole) = m.groups.first() else {
        return replacement.to_owned();
    };
    while let Some(&c) = chars.get(i) {
        let (true, Some(n)) = (c == '$', chars.get(i + 1).copied()) else {
            out.push(c);
            i += 1;
            continue;
        };
        match n {
            '$' => {
                out.push('$');
                i += 2;
            }
            '&' => {
                out.push_str(&whole.value);
                i += 2;
            }
            '`' => {
                let end = byte_of_utf16(&m.input, whole.index).unwrap_or(0);
                out.push_str(&m.input[..end]);
                i += 2;
            }
            '\'' => {
                let end =
                    byte_of_utf16(&m.input, whole.index + whole.length).unwrap_or(m.input.len());
                out.push_str(&m.input[end..]);
                i += 2;
            }
            '+' => {
                if let Some(last) = m.groups.iter().rev().find(|g| g.success && g.name != "0") {
                    out.push_str(&last.value);
                }
                i += 2;
            }
            '_' => {
                out.push_str(&m.input);
                i += 2;
            }
            '{' => {
                let (name, j) = take_until(&chars, i + 2, &['}']);
                if j < chars.len() {
                    match m.groups.iter().find(|g| g.name == name) {
                        Some(g) => {
                            out.push_str(&g.value);
                            i = j + 1;
                        }
                        None => {
                            out.push('$');
                            i += 1;
                        }
                    }
                } else {
                    out.push('$');
                    i += 1;
                }
            }
            d if d.is_ascii_digit() => {
                let mut j = i + 1;
                let mut number = String::new();
                while let Some(&digit) = chars.get(j)
                    && digit.is_ascii_digit()
                    && number.len() < 2
                {
                    number.push(digit);
                    j += 1;
                }
                let mut used = number.clone();
                let mut group = m.groups.iter().find(|g| g.name == used);
                if group.is_none() && used.len() == 2 {
                    used.truncate(1);
                    group = m.groups.iter().find(|g| g.name == used);
                }
                match group {
                    Some(g) => {
                        out.push_str(&g.value);
                        i += 1 + used.len();
                    }
                    None => {
                        out.push('$');
                        i += 1;
                    }
                }
            }
            _ => {
                out.push('$');
                i += 1;
            }
        }
    }
    out
}

enum Replacer {
    Text(String),
    Evaluator(nurt_ps_runtime::value::ScriptBlockRef),
}

/// Returns the replacer that the value describes.
fn replacer_of(cx: &mut dyn CallContext, value: &Value) -> Replacer {
    match value {
        Value::ScriptBlock(block) => Replacer::Evaluator(block.clone()),
        other => Replacer::Text(text_arg(cx, other)),
    }
}

/// Replaces the matches of the expression in the input.
fn replace_in(
    cx: &mut dyn CallContext,
    regex: &Arc<RegexData>,
    input: &Arc<str>,
    replacer: &Replacer,
    count: i64,
    start_byte: usize,
) -> Result<String, RuntimeError> {
    let mut out = String::with_capacity(input.len());
    let mut last = start_byte.min(input.len());
    out.push_str(&input[..last]);
    let mut pos = start_byte;
    let mut done = 0i64;
    while count < 0 || done < count {
        let Some(m) = find_from(regex, input, pos)? else {
            break;
        };
        let Some(whole) = m.groups.first() else {
            break;
        };
        let begin = byte_of_utf16(input, whole.index).unwrap_or(0);
        let end = begin + whole.value.len();
        out.push_str(&input[last..begin]);
        let next = m.next_byte;
        match replacer {
            Replacer::Text(text) => out.push_str(&expand(text, &m)),
            Replacer::Evaluator(block) => {
                let value = match_value(MatchData {
                    regex: m.regex.clone(),
                    input: m.input.clone(),
                    groups: m.groups.clone(),
                    next_byte: m.next_byte,
                })?;
                let results =
                    cx.invoke_script_block(block, None, Some(value.clone()), vec![value])?;
                let text = match results.as_slice() {
                    [] => String::new(),
                    [only] => cx.to_text(only),
                    _ => cx.to_text(&Value::array(results)),
                };
                out.push_str(&text);
            }
        }
        last = end;
        done += 1;
        pos = next;
        if pos > input.len() {
            break;
        }
    }
    out.push_str(&input[last.min(input.len())..]);
    Ok(out)
}

/// Splits the input at the matches of the expression.
fn split_in(
    regex: &Arc<RegexData>,
    input: &Arc<str>,
    count: i64,
) -> Result<Vec<String>, RuntimeError> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let mut pieces: Vec<String> = Vec::new();
    let mut last = 0usize;
    let mut pos = 0usize;
    let mut splits = 0i64;
    while count < 0 || splits < count - 1 {
        let Some(m) = find_from(regex, input, pos)? else {
            break;
        };
        let Some(whole) = m.groups.first() else {
            break;
        };
        let begin = byte_of_utf16(input, whole.index).unwrap_or(0);
        let end = begin + whole.value.len();
        if end == begin && begin == 0 && last == 0 && input.is_empty() {
            break;
        }
        pieces.push(input[last..begin].to_owned());
        for g in m.groups.iter().skip(1) {
            if g.success {
                pieces.push(g.value.clone());
            }
        }
        last = end;
        splits += 1;
        pos = m.next_byte;
        if pos > input.len() {
            break;
        }
    }
    pieces.push(input[last.min(input.len())..].to_owned());
    Ok(pieces)
}

/// Escapes the metacharacters of a pattern as `Regex.Escape` does.
pub(crate) fn escape_pattern(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 4);
    for ch in text.chars() {
        match ch {
            '\\' | '*' | '+' | '?' | '|' | '{' | '[' | '(' | ')' | '^' | '$' | '.' | '#' | ' ' => {
                if ch == ' ' {
                    out.push_str("\\ ");
                } else {
                    out.push('\\');
                    out.push(ch);
                }
            }
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{c}' => out.push_str("\\f"),
            other => out.push(other),
        }
    }
    out
}

/// Removes the escaping from the pattern text.
fn unescape_pattern(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while let Some(&current) = chars.get(i) {
        if current == '\\'
            && let Some(&n) = chars.get(i + 1)
        {
            match n {
                't' => out.push('\t'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                'f' => out.push('\u{c}'),
                'e' => out.push('\u{1b}'),
                'a' => out.push('\u{7}'),
                other => out.push(other),
            }
            i += 2;
        } else {
            out.push(current);
            i += 1;
        }
    }
    out
}

/// Returns the options given in the arguments.
fn options_arg(args: &[Value]) -> i128 {
    for item in args {
        if let Value::Enum(e) = item {
            return e.value;
        }
    }
    args.iter()
        .rev()
        .find_map(|a| match a {
            Value::String(_) => enum_arg(a, REGEX_OPTIONS),
            other => plain_i128(other),
        })
        .unwrap_or(0)
}

/// Returns the input text given by the value.
fn input_arg(cx: &mut dyn CallContext, value: &Value) -> Result<Arc<str>, RuntimeError> {
    if value.is_null() {
        return Err(arg_null("input"));
    }
    Ok(Arc::from(text_arg(cx, value)))
}

/// Returns the compiled expression held by the object.
fn regex_of(obj: &BclObject) -> Option<&Arc<RegexData>> {
    obj.data::<Arc<RegexData>>()
}

/// Builds the expression value from the compiled data.
fn regex_value(data: Arc<RegexData>) -> ValueResult {
    make("System.Text.RegularExpressions.Regex", data)
}

/// Returns the byte offset of the start position that the value gives.
fn start_byte(
    cx: &mut dyn CallContext,
    input: &Arc<str>,
    value: &Value,
) -> Result<usize, RuntimeError> {
    let at = to_usize(cx, value, "startat")?;
    byte_of_utf16(input, at).ok_or_else(|| arg_range("startat"))
}

/// `System.Text.RegularExpressions.Regex`.
pub(crate) struct RegexModule;

impl Module for RegexModule {
    /// Constructs the expression from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args.len() {
            1..=3 => {
                if arg(args, 0).is_null() {
                    return Err(arg_null("pattern"));
                }
                let pattern = text_arg(cx, &arg(args, 0));
                let options = options_arg(args.get(1..).unwrap_or_default());
                regex_value(compile(&pattern, options)?)
            }
            _ => Err(crate::util::no_ctor("System.Text.RegularExpressions.Regex")),
        }
    }

    /// Converts the value to an expression.
    fn convert_from(
        &self,
        _ty: &BclType,
        value: &Value,
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        match value {
            Value::String(text) => Ok(Some(regex_value(compile(text, 0)?)?)),
            _ => Ok(None),
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        match name {
            "infinitematchtimeout" => Ok(Some(Value::TimeSpan(
                nurt_ps_runtime::value::PsTimeSpan::from_ticks(-10_000),
            ))),
            _ => Ok(None),
        }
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
            ("escape", 1) => Ok(Some(Value::string(escape_pattern(&text_arg(
                cx,
                &arg(args, 0),
            ))))),
            ("unescape", 1) => Ok(Some(Value::string(unescape_pattern(&text_arg(
                cx,
                &arg(args, 0),
            ))))),
            ("ismatch", 2..=4) => {
                let input = input_arg(cx, &arg(args, 0))?;
                let regex = compile(
                    &text_arg(cx, &arg(args, 1)),
                    options_arg(args.get(2..).unwrap_or_default()),
                )?;
                Ok(Some(Value::Bool(find_from(&regex, &input, 0)?.is_some())))
            }
            ("match", 2..=4) => {
                let input = input_arg(cx, &arg(args, 0))?;
                let regex = compile(
                    &text_arg(cx, &arg(args, 1)),
                    options_arg(args.get(2..).unwrap_or_default()),
                )?;
                match find_from(&regex, &input, 0)? {
                    Some(m) => Ok(Some(match_value(m)?)),
                    None => Ok(Some(failed_match(&regex, &input)?)),
                }
            }
            ("matches", 2..=4) => {
                let input = input_arg(cx, &arg(args, 0))?;
                let regex = compile(
                    &text_arg(cx, &arg(args, 1)),
                    options_arg(args.get(2..).unwrap_or_default()),
                )?;
                Ok(Some(matches_value(&regex, &input, 0)?))
            }
            ("replace", 3..=5) => {
                let input = input_arg(cx, &arg(args, 0))?;
                let regex = compile(
                    &text_arg(cx, &arg(args, 1)),
                    options_arg(args.get(3..).unwrap_or_default()),
                )?;
                let replacer = replacer_of(cx, &arg(args, 2));
                Ok(Some(Value::string(replace_in(
                    cx, &regex, &input, &replacer, -1, 0,
                )?)))
            }
            ("split", 2..=4) => {
                let input = input_arg(cx, &arg(args, 0))?;
                let regex = compile(
                    &text_arg(cx, &arg(args, 1)),
                    options_arg(args.get(2..).unwrap_or_default()),
                )?;
                let pieces = split_in(&regex, &input, -1)?;
                Ok(Some(crate::util::string_array(cx, &pieces)))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(r) = regex_of(obj) else {
            return Ok(None);
        };
        Ok(Some(match name {
            "options" => {
                crate::util::enum_value("System.Text.RegularExpressions.RegexOptions", r.options)
            }
            "righttoleft" => Value::Bool(false),
            "matchtimeout" => {
                Value::TimeSpan(nurt_ps_runtime::value::PsTimeSpan::from_ticks(-10_000))
            }
            _ => {
                let _ = cx;
                return Ok(None);
            }
        }))
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(r) = regex_of(obj) else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("ismatch", 1 | 2) => {
                let input = input_arg(cx, &arg(args, 0))?;
                let start = if args.len() == 2 {
                    start_byte(cx, &input, &arg(args, 1))?
                } else {
                    0
                };
                Ok(Some(Value::Bool(find_from(r, &input, start)?.is_some())))
            }
            ("match", 1..=3) => {
                let input = input_arg(cx, &arg(args, 0))?;
                let start = if args.len() >= 2 {
                    start_byte(cx, &input, &arg(args, 1))?
                } else {
                    0
                };
                let found = if args.len() == 3 {
                    let length = to_usize(cx, &arg(args, 2), "length")?;
                    let end = byte_of_utf16(&input, utf16_index(&input, start) + length)
                        .ok_or_else(|| arg_range("length"))?;
                    let slice: Arc<str> = Arc::from(&input[..end]);
                    find_from(r, &slice, start)?
                } else {
                    find_from(r, &input, start)?
                };
                match found {
                    Some(m) => Ok(Some(match_value(m)?)),
                    None => Ok(Some(failed_match(r, &input)?)),
                }
            }
            ("matches", 1 | 2) => {
                let input = input_arg(cx, &arg(args, 0))?;
                let start = if args.len() == 2 {
                    start_byte(cx, &input, &arg(args, 1))?
                } else {
                    0
                };
                Ok(Some(matches_value(r, &input, start)?))
            }
            ("replace", 2..=4) => {
                let input = input_arg(cx, &arg(args, 0))?;
                let replacer = replacer_of(cx, &arg(args, 1));
                let count = if args.len() >= 3 {
                    to_i64(cx, &arg(args, 2))?
                } else {
                    -1
                };
                let start = if args.len() == 4 {
                    start_byte(cx, &input, &arg(args, 3))?
                } else {
                    0
                };
                Ok(Some(Value::string(replace_in(
                    cx, r, &input, &replacer, count, start,
                )?)))
            }
            ("split", 1..=3) => {
                let input = input_arg(cx, &arg(args, 0))?;
                let count = if args.len() >= 2 {
                    to_i64(cx, &arg(args, 1))?
                } else {
                    -1
                };
                let pieces = split_in(r, &input, count)?;
                Ok(Some(crate::util::string_array(cx, &pieces)))
            }
            ("getgroupnames", 0) => Ok(Some(crate::util::string_array(cx, &r.names))),
            ("getgroupnumbers", 0) => {
                let numbers: Vec<i32> =
                    (0..num_traits::AsPrimitive::<i32>::as_(r.names.len())).collect();
                Ok(Some(crate::util::int_array(cx, &numbers)))
            }
            ("groupnamefromnumber", 1) => {
                let n = to_usize(cx, &arg(args, 0), "i")?;
                Ok(Some(Value::string(
                    r.names.get(n).cloned().unwrap_or_default(),
                )))
            }
            ("groupnumberfromname", 1) => {
                let wanted = text_arg(cx, &arg(args, 0));
                Ok(Some(Value::Int32(
                    r.names
                        .iter()
                        .position(|n| *n == wanted)
                        .map_or(-1, num_traits::AsPrimitive::<i32>::as_),
                )))
            }
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        regex_of(obj).map(|r| r.pattern.clone()).unwrap_or_default()
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Escape", "string Escape(string str)"),
                ("Unescape", "string Unescape(string str)"),
                (
                    "IsMatch",
                    "bool IsMatch(string input, string pattern), bool IsMatch(string input, string pattern, System.Text.RegularExpressions.RegexOptions options)",
                ),
                (
                    "Match",
                    "System.Text.RegularExpressions.Match Match(string input, string pattern), System.Text.RegularExpressions.Match Match(string input, string pattern, System.Text.RegularExpressions.RegexOptions options)",
                ),
                (
                    "Matches",
                    "System.Text.RegularExpressions.MatchCollection Matches(string input, string pattern), System.Text.RegularExpressions.MatchCollection Matches(string input, string pattern, System.Text.RegularExpressions.RegexOptions options)",
                ),
                (
                    "Replace",
                    "string Replace(string input, string pattern, string replacement), string Replace(string input, string pattern, System.Text.RegularExpressions.MatchEvaluator evaluator), string Replace(string input, string pattern, string replacement, System.Text.RegularExpressions.RegexOptions options)",
                ),
                (
                    "Split",
                    "string[] Split(string input, string pattern), string[] Split(string input, string pattern, System.Text.RegularExpressions.RegexOptions options)",
                ),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Options",
                    "System.Text.RegularExpressions.RegexOptions Options {get;}",
                ),
                ("RightToLeft", "bool RightToLeft {get;}"),
                ("GetGroupNames", "string[] GetGroupNames()"),
                ("GetGroupNumbers", "int[] GetGroupNumbers()"),
                ("GroupNameFromNumber", "string GroupNameFromNumber(int i)"),
                (
                    "GroupNumberFromName",
                    "int GroupNumberFromName(string name)",
                ),
                (
                    "IsMatch",
                    "bool IsMatch(string input), bool IsMatch(string input, int startat)",
                ),
                (
                    "Match",
                    "System.Text.RegularExpressions.Match Match(string input), System.Text.RegularExpressions.Match Match(string input, int startat), System.Text.RegularExpressions.Match Match(string input, int beginning, int length)",
                ),
                (
                    "Matches",
                    "System.Text.RegularExpressions.MatchCollection Matches(string input), System.Text.RegularExpressions.MatchCollection Matches(string input, int startat)",
                ),
                (
                    "Replace",
                    "string Replace(string input, string replacement), string Replace(string input, string replacement, int count), string Replace(string input, string replacement, int count, int startat), string Replace(string input, System.Text.RegularExpressions.MatchEvaluator evaluator)",
                ),
                (
                    "Split",
                    "string[] Split(string input), string[] Split(string input, int count)",
                ),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

/// Builds the collection of the matches of the expression in the input.
fn matches_value(regex: &Arc<RegexData>, input: &Arc<str>, start: usize) -> ValueResult {
    let found = all_matches(regex, input, start)?;
    let mut items = Vec::with_capacity(found.len());
    for m in found {
        items.push(match_value(m)?);
    }
    list_value(
        "System.Text.RegularExpressions.MatchCollection",
        items,
        Vec::new(),
    )
}

/// Returns the match data held by the object.
fn match_of(obj: &BclObject) -> Option<&MatchData> {
    obj.data::<MatchData>()
}

/// Returns the group selected by the name or the number.
fn group_for<'a>(m: &'a MatchData, key: &Value) -> Option<&'a GroupInfo> {
    match key {
        Value::String(name) => m.groups.iter().find(|g| g.name == **name),
        other => plain_i128(other)
            .and_then(|n| usize::try_from(n).ok())
            .and_then(|n| m.groups.get(n)),
    }
}

/// Builds the group of a failed match with the name.
fn empty_group(name: &str) -> GroupInfo {
    GroupInfo {
        name: name.to_owned(),
        success: false,
        index: 0,
        length: 0,
        value: String::new(),
    }
}

/// `System.Text.RegularExpressions.Match`.
pub(crate) struct MatchModule;

impl Module for MatchModule {
    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(m) = match_of(obj) else {
            return Ok(None);
        };
        let Some(whole) = m.groups.first() else {
            return Ok(None);
        };
        Ok(Some(match name {
            "success" => Value::Bool(whole.success),
            "value" => Value::string(whole.value.as_str()),
            "index" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(whole.index)),
            "length" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(whole.length)),
            "name" => Value::string("0"),
            "groups" => {
                let mut items = Vec::with_capacity(m.groups.len());
                let mut names = Vec::with_capacity(m.groups.len());
                for g in &m.groups {
                    items.push(group_value(g, GROUP)?);
                    names.push(g.name.clone());
                }
                list_value(
                    "System.Text.RegularExpressions.GroupCollection",
                    items,
                    names,
                )?
            }
            "captures" => list_value(
                "System.Text.RegularExpressions.CaptureCollection",
                if whole.success {
                    vec![group_value(whole, CAPTURE)?]
                } else {
                    Vec::new()
                },
                Vec::new(),
            )?,
            _ => return Ok(None),
        }))
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(m) = match_of(obj) else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("nextmatch", 0) => {
                if !m.groups.first().is_some_and(|g| g.success) || m.next_byte > m.input.len() {
                    return Ok(Some(failed_match(&m.regex, &m.input)?));
                }
                match find_from(&m.regex, &m.input, m.next_byte)? {
                    Some(next) => Ok(Some(match_value(next)?)),
                    None => Ok(Some(failed_match(&m.regex, &m.input)?)),
                }
            }
            ("result", 1) => {
                let pattern = text_arg(cx, &arg(args, 0));
                Ok(Some(Value::string(expand(&pattern, m))))
            }
            ("tostring", 0) => Ok(Some(Value::string(
                m.groups.first().map_or("", |g| g.value.as_str()),
            ))),
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        match_of(obj)
            .and_then(|m| m.groups.first().map(|g| g.value.clone()))
            .unwrap_or_default()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Captures",
                    "System.Text.RegularExpressions.CaptureCollection Captures {get;}",
                ),
                (
                    "Groups",
                    "System.Text.RegularExpressions.GroupCollection Groups {get;}",
                ),
                ("Index", "int Index {get;}"),
                ("Length", "int Length {get;}"),
                ("Name", "string Name {get;}"),
                ("Success", "bool Success {get;}"),
                ("Value", "string Value {get;}"),
                (
                    "NextMatch",
                    "System.Text.RegularExpressions.Match NextMatch()",
                ),
                ("Result", "string Result(string replacement)"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

/// `Group` and `Capture`.
pub(crate) struct GroupModule;

impl Module for GroupModule {
    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(g) = obj.data::<GroupData>() else {
            return Ok(None);
        };
        let info = &g.0;
        Ok(Some(match name {
            "success" => Value::Bool(info.success),
            "value" => Value::string(info.value.as_str()),
            "index" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(info.index)),
            "length" => Value::Int32(num_traits::AsPrimitive::<i32>::as_(info.length)),
            "name" => Value::string(info.name.as_str()),
            "captures" => list_value(
                "System.Text.RegularExpressions.CaptureCollection",
                if info.success {
                    vec![group_value(info, CAPTURE)?]
                } else {
                    Vec::new()
                },
                Vec::new(),
            )?,
            _ => return Ok(None),
        }))
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.data::<GroupData>()
            .map(|g| g.0.value.clone())
            .unwrap_or_default()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Captures",
                    "System.Text.RegularExpressions.CaptureCollection Captures {get;}",
                ),
                ("Index", "int Index {get;}"),
                ("Length", "int Length {get;}"),
                ("Name", "string Name {get;}"),
                ("Success", "bool Success {get;}"),
                ("Value", "string Value {get;}"),
                ("ToString", "string ToString()"),
            ],
            false,
        )
    }
}

/// `MatchCollection`, `GroupCollection` and `CaptureCollection`.
pub(crate) struct CollectionModule;

impl Module for CollectionModule {
    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        let Some(l) = obj.data::<ListData>() else {
            return Ok(None);
        };
        match name {
            "count" => Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                l.items.len(),
            )))),
            "issynchronized" => Ok(Some(Value::Bool(false))),
            "isreadonly" => Ok(Some(Value::Bool(true))),
            "keys" => Ok(Some(Value::array(
                l.names.iter().map(|n| Value::string(n.as_str())).collect(),
            ))),
            "values" => Ok(Some(Value::array(l.items.clone()))),
            _ => {
                if l.names.is_empty() {
                    return Ok(None);
                }
                match l.names.iter().position(|n| n.eq_ignore_ascii_case(name)) {
                    Some(p) if !name.chars().all(|c| c.is_ascii_digit()) => {
                        Ok(l.items.get(p).cloned())
                    }
                    _ => Ok(None),
                }
            }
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
        let Some(l) = obj.data::<ListData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("getenumerator", 0) => Ok(Some(Value::array(l.items.clone()))),
            ("item", 1) => self.obj_index_get(obj, &arg(args, 0), cx),
            ("copyto", 2) => {
                if let Value::Array(target) = &arg(args, 0) {
                    let start = to_usize(cx, &arg(args, 1), "index")?;
                    let mut slots = target.items.write();
                    if start + l.items.len() > slots.len() {
                        return Err(arg_range("index"));
                    }
                    for (slot, item) in slots
                        .get_mut(start..)
                        .unwrap_or_default()
                        .iter_mut()
                        .zip(&l.items)
                    {
                        *slot = item.clone();
                    }
                    return Ok(Some(Value::AutomationNull));
                }
                Err(arg_null("array"))
            }
            ("containskey", 1) => {
                let key = text_arg(cx, &arg(args, 0));
                Ok(Some(Value::Bool(l.names.contains(&key))))
            }
            _ => Ok(None),
        }
    }

    /// Returns the items that the object enumerates.
    fn obj_enumerate(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> Option<Vec<Value>> {
        obj.data::<ListData>().map(|l| l.items.clone())
    }

    /// Returns the item at the index.
    fn obj_index_get(
        &self,
        obj: &BclObject,
        index: &Value,
        _cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(l) = obj.data::<ListData>() else {
            return Ok(None);
        };
        match index {
            Value::String(name) if !l.names.is_empty() => {
                match l.names.iter().position(|n| n == &**name) {
                    Some(p) => Ok(l.items.get(p).cloned()),
                    None => Ok(Some(group_value(&empty_group(name), GROUP)?)),
                }
            }
            other => {
                let Some(n) = plain_i128(other) else {
                    return Ok(None);
                };
                match usize::try_from(n).ok().and_then(|i| l.items.get(i)) {
                    Some(v) => Ok(Some(v.clone())),
                    None if !l.names.is_empty() => {
                        Ok(Some(group_value(&empty_group(&n.to_string()), GROUP)?))
                    }
                    None => Err(arg_range("i")),
                }
            }
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("Count", "int Count {get;}"),
                ("Item", "System.Object Item(int i) {get;}"),
                (
                    "GetEnumerator",
                    "System.Collections.IEnumerator GetEnumerator()",
                ),
                ("CopyTo", "void CopyTo(array array, int arrayIndex)"),
            ],
            false,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
