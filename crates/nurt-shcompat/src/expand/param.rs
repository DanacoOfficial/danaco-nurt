// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::expand::param
// Responsibility:   Parameter expansion: every form of `$name` and `${...}`.
// Dependencies:     ansic, ast, expand, pattern, prompt, state, vars
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parameter expansion: every form of `$name` and `${...}`.

use super::builder::Builder;
use super::{
    Host, arithmetic, arithmetic_prefixed, assign_element, assign_scalar, expand_parts,
    expand_pattern, expand_replacement, expand_word,
};
use crate::ansic;
use crate::ast::{ParamExp, ParamOp, ReplaceAnchor, Subscript, Word, WordPart};
use crate::flow::{Flow, Interrupt};
use crate::pattern::Pattern;
use crate::prompt;
use crate::state::State;
use crate::vars::{Value, is_valid_name};

/// The value that a reference to a parameter has.
#[derive(Debug, Clone, PartialEq)]
enum PValue {
    Unset,
    Scalar(String),
    List { values: Vec<String>, at: bool },
}

/// What an expansion contributes to the word.
#[derive(Debug)]
enum Out {
    Nothing,
    Text(String),
    List { values: Vec<String>, at: bool },
}

/// Expands one parameter reference and appends the result to `builder`.
pub(super) fn expand_param(
    host: &mut dyn Host,
    exp: &ParamExp,
    quoted: bool,
    builder: &mut Builder,
) -> Flow<()> {
    match &exp.op {
        ParamOp::NamesWithPrefix { at } => {
            let names: Vec<String> = host
                .state()
                .vars
                .names()
                .into_iter()
                .filter(|name| name.starts_with(&exp.name))
                .collect();
            emit(
                host,
                builder,
                quoted,
                Out::List {
                    values: names,
                    at: *at,
                },
            );
            return Ok(());
        }
        ParamOp::Keys { at } => {
            let keys = host
                .state()
                .vars
                .get(&exp.name)
                .and_then(|variable| variable.value.as_ref())
                .map(Value::keys)
                .unwrap_or_default();
            emit(
                host,
                builder,
                quoted,
                Out::List {
                    values: keys,
                    at: *at,
                },
            );
            return Ok(());
        }
        _ => {}
    }
    let value = resolve(host, exp)?;
    let out = match &exp.op {
        ParamOp::Value => {
            check_set(host, exp, &value)?;
            to_out(value)
        }
        ParamOp::Length => {
            check_set(host, exp, &value)?;
            let utf8 = host.state().locale_is_utf8();
            Out::Text(length_of(&value, utf8).to_string())
        }
        ParamOp::Default { colon, word } => {
            if triggers(&value, *colon) {
                return expand_branch(host, &word.parts, quoted, builder);
            }
            to_out(value)
        }
        ParamOp::Assign { colon, word } => {
            if triggers(&value, *colon) {
                Out::Text(assign_default(host, exp, word)?)
            } else {
                to_out(value)
            }
        }
        ParamOp::Error { colon, word } => {
            if triggers(&value, *colon) {
                return Err(raise_error(host, exp, word, *colon)?);
            }
            to_out(value)
        }
        ParamOp::Alternative { colon, word } => {
            if triggers(&value, *colon) {
                Out::Nothing
            } else {
                return expand_branch(host, &word.parts, quoted, builder);
            }
        }
        ParamOp::TrimPrefix { longest, pattern } => {
            check_set(host, exp, &value)?;
            let compiled = compile(host, pattern)?;
            map_text(value, |text| trim_prefix(text, &compiled, *longest))
        }
        ParamOp::TrimSuffix { longest, pattern } => {
            check_set(host, exp, &value)?;
            let compiled = compile(host, pattern)?;
            map_text(value, |text| trim_suffix(text, &compiled, *longest))
        }
        ParamOp::Replace {
            all,
            anchor,
            pattern,
            replacement,
        } => {
            check_set(host, exp, &value)?;
            let pattern_text = expand_pattern(host, pattern)?;
            let mut replacement_text = match replacement {
                Some(word) => expand_replacement(host, word)?,
                None => String::new(),
            };
            let state = host.state();
            let compiled = Pattern::parse(&pattern_text, state.options.shopt("extglob"), false);
            let patsub = state.options.shopt("patsub_replacement");
            if !patsub {
                // Without `patsub_replacement` the escapes are not interpreted.
                replacement_text = replacement_text.replace("\\&", "&").replace("\\\\", "\\");
            }
            map_text(value, |text| {
                replace(
                    text,
                    &compiled,
                    &pattern_text,
                    &replacement_text,
                    *all,
                    *anchor,
                    patsub,
                )
            })
        }
        ParamOp::Substring { offset, length } => {
            check_set(host, exp, &value)?;
            substring(host, exp, value, offset, length.as_ref())?
        }
        ParamOp::CaseChange {
            upper,
            all,
            pattern,
        } => {
            check_set(host, exp, &value)?;
            let compiled = match pattern {
                Some(word) => Some(compile(host, word)?),
                None => None,
            };
            let utf8 = host.state().locale_is_utf8();
            map_text(value, |text| {
                change_case(text, *upper, *all, compiled.as_ref(), utf8)
            })
        }
        ParamOp::ToggleCase { all, pattern } => {
            check_set(host, exp, &value)?;
            let compiled = match pattern {
                Some(word) => Some(compile(host, word)?),
                None => None,
            };
            let utf8 = host.state().locale_is_utf8();
            map_text(value, |text| {
                toggle_case(text, *all, compiled.as_ref(), utf8)
            })
        }
        ParamOp::Transform(kind) => {
            check_set(host, exp, &value)?;
            transform(host, exp, value, *kind)?
        }
        ParamOp::NamesWithPrefix { .. } | ParamOp::Keys { .. } => Out::Nothing,
    };
    emit(host, builder, quoted, out);
    Ok(())
}

/// Returns the label of the expansion for error messages.
fn label(exp: &ParamExp) -> String {
    describe(exp, true)
}

/// Describes the parameter for an error message. A positional parameter is
/// shown as `$N`, except in the message about an unbound parameter written in
/// braces; `unbound` selects that form, which also shows `${!name}` as `!name`.
fn describe(exp: &ParamExp, positional_dollar: bool) -> String {
    let positional =
        exp.name != "0" && !exp.name.is_empty() && exp.name.chars().all(|c| c.is_ascii_digit());
    let base = if positional && (positional_dollar || !exp.braced) {
        format!("${}", exp.name)
    } else if !positional_dollar && exp.indirect {
        format!("!{}", exp.name)
    } else {
        exp.name.clone()
    };
    match &exp.subscript {
        Some(crate::ast::Subscript::Index(word)) => {
            format!("{base}[{}]", word.static_text().unwrap_or_default())
        }
        _ => base,
    }
}

/// The transfer of control after an error that a non-interactive shell cannot
/// recover from, such as an unbound variable under `set -u`.
pub(super) fn fatal(state: &mut State) -> Interrupt {
    if state.options.interactive {
        Interrupt::Discard(1)
    } else {
        state.fatal_expansion = true;
        // dash ends with status 2 after an expansion error.
        Interrupt::Exit(if state.dialect == crate::dialect::Dialect::Sh {
            2
        } else {
            1
        })
    }
}

/// Checks that the value is set when the expansion requires it.
fn check_set(host: &mut dyn Host, exp: &ParamExp, value: &PValue) -> Flow<()> {
    if *value == PValue::Unset {
        let state = host.state();
        if state.options.nounset && exp.name != "@" && exp.name != "*" {
            state.report(&format!("{}: unbound variable", describe(exp, false)));
            return Err(fatal(state));
        }
    }
    Ok(())
}

/// Returns whether the value triggers the operator of the expansion.
fn triggers(value: &PValue, colon: bool) -> bool {
    match value {
        PValue::Unset => true,
        PValue::Scalar(text) => colon && text.is_empty(),
        PValue::List { values, .. } => {
            values.is_empty() || (colon && values.iter().all(String::is_empty))
        }
    }
}

/// Converts the value to the output of the expansion.
fn to_out(value: PValue) -> Out {
    match value {
        PValue::Unset => Out::Nothing,
        PValue::Scalar(text) => Out::Text(text),
        PValue::List { values, at } => Out::List { values, at },
    }
}

/// Returns the length of the value in characters or bytes.
fn length_of(value: &PValue, utf8: bool) -> usize {
    match value {
        PValue::Unset => 0,
        PValue::Scalar(text) if utf8 => text.chars().count(),
        PValue::Scalar(text) => text.len(),
        PValue::List { values, .. } => values.len(),
    }
}

/// Maps each text of the value with the function.
fn map_text(value: PValue, mut f: impl FnMut(&str) -> String) -> Out {
    match value {
        PValue::Unset => Out::Nothing,
        PValue::Scalar(text) => Out::Text(f(&text)),
        PValue::List { values, at } => Out::List {
            values: values.iter().map(|text| f(text)).collect(),
            at,
        },
    }
}

/// Emits the output of the expansion into the builder.
fn emit(host: &mut dyn Host, builder: &mut Builder, quoted: bool, out: Out) {
    match out {
        Out::Nothing => {}
        Out::Text(text) => builder.push_expansion(&text, quoted),
        Out::List { values, at } => {
            if quoted || !builder.splits() {
                if at {
                    for (index, value) in values.iter().enumerate() {
                        if index > 0 {
                            builder.close_current(true);
                        }
                        builder.push_text(value, true);
                    }
                    builder.at_lists += 1;
                } else {
                    let joiner = host.state().ifs_joiner();
                    builder.push_text(&values.join(&joiner), true);
                }
            } else {
                for (index, value) in values.iter().enumerate() {
                    if index > 0 {
                        builder.close_current(false);
                    }
                    builder.add_split(value);
                }
            }
        }
    }
}

/// Expands the word of `${name:-word}` or `${name:+word}`. Outside double
/// quotes the unquoted text of the word is subject to word splitting.
fn expand_branch(
    host: &mut dyn Host,
    parts: &[WordPart],
    quoted: bool,
    builder: &mut Builder,
) -> Flow<()> {
    if quoted {
        return expand_parts(host, parts, true, builder);
    }
    for part in parts {
        match part {
            WordPart::Literal(text) => builder.push_expansion(text, false),
            other => expand_parts(host, std::slice::from_ref(other), false, builder)?,
        }
    }
    Ok(())
}

/// Resolves the value of the expansion.
fn resolve(host: &mut dyn Host, exp: &ParamExp) -> Flow<PValue> {
    if exp.indirect
        && exp.subscript.is_none()
        && let Some(variable) = host.state().vars.snapshot(&exp.name)
        && variable.nameref
    {
        // `${!ref}` of a name reference is the name that it refers to.
        return Ok(match variable.value.as_ref().and_then(Value::scalar) {
            Some(target) => PValue::Scalar(target.to_owned()),
            None => PValue::Unset,
        });
    }
    let base = lookup(host, &exp.name, exp.subscript.as_ref())?;
    if !exp.indirect {
        return Ok(base);
    }
    let target = match base {
        PValue::Scalar(text) => text,
        PValue::List { values, .. } => values.into_iter().next().unwrap_or_default(),
        PValue::Unset => String::new(),
    };
    if target.is_empty() {
        return Ok(PValue::Unset);
    }
    if let Some(open) = target.find('[')
        && let Some(inner) = target[open + 1..].strip_suffix(']')
    {
        let name = &target[..open];
        return match inner {
            "@" => lookup(host, name, Some(&Subscript::At)),
            "*" => lookup(host, name, Some(&Subscript::Star)),
            text => lookup_element(host, name, text),
        };
    }
    lookup(host, &target, None)
}

/// Looks up the variable with the optional subscript.
fn lookup(host: &mut dyn Host, name: &str, subscript: Option<&Subscript>) -> Flow<PValue> {
    match subscript {
        None => Ok(lookup_plain(host.state(), name)),
        Some(Subscript::At) => Ok(lookup_list(host.state(), name, true)),
        Some(Subscript::Star) => Ok(lookup_list(host.state(), name, false)),
        Some(Subscript::Index(word)) => {
            let text = expand_word(host, word)?;
            lookup_element(host, name, &text)
        }
    }
}

/// Looks up the plain variable or the special parameter.
fn lookup_plain(state: &mut State, name: &str) -> PValue {
    match name {
        "@" => PValue::List {
            values: state.positional.clone(),
            at: true,
        },
        "*" => PValue::List {
            values: state.positional.clone(),
            at: false,
        },
        "#" => PValue::Scalar(state.positional.len().to_string()),
        "?" => PValue::Scalar(state.status.to_string()),
        "-" => PValue::Scalar(state.options.flags(state.dialect)),
        "$" => PValue::Scalar(state.shell_pid.to_string()),
        "!" => state
            .background_pid
            .map_or(PValue::Unset, |pid| PValue::Scalar(pid.to_string())),
        "0" => PValue::Scalar(state.arg0.clone()),
        _ if !name.is_empty() && name.chars().all(|c| c.is_ascii_digit()) => name
            .parse::<usize>()
            .ok()
            .and_then(|number| state.positional.get(number.wrapping_sub(1)))
            .map_or(PValue::Unset, |text| PValue::Scalar(text.clone())),
        _ => state.get_var(name).map_or(PValue::Unset, PValue::Scalar),
    }
}

/// Looks up the list of the positional parameters or the array.
fn lookup_list(state: &mut State, name: &str, at: bool) -> PValue {
    if name == "@" || name == "*" {
        return lookup_plain(state, name);
    }
    let values = match state
        .vars
        .get(name)
        .and_then(|variable| variable.value.as_ref())
    {
        Some(value) => value.values(),
        None => state
            .get_var(name)
            .map(|text| vec![text])
            .unwrap_or_default(),
    };
    PValue::List { values, at }
}

/// Looks up the element of the array by the subscript text.
fn lookup_element(host: &mut dyn Host, name: &str, text: &str) -> Flow<PValue> {
    let kind = host
        .state()
        .vars
        .get(name)
        .and_then(|variable| variable.value.clone());
    match kind {
        Some(Value::Assoc(pairs)) => Ok(pairs
            .iter()
            .find(|(key, _)| key == text)
            .map_or(PValue::Unset, |(_, value)| PValue::Scalar(value.clone()))),
        Some(Value::Indexed(_) | Value::Scalar(_)) => {
            let mut index = arithmetic(host, text)?;
            if index < 0 {
                let max = host.state().vars.max_index(name).unwrap_or(-1);
                index += max + 1;
                if index < 0 {
                    host.state().report(&format!("{name}: bad array subscript"));
                    return Ok(PValue::Unset);
                }
            }
            Ok(host
                .state()
                .vars
                .element_by_index(name, index)
                .map_or(PValue::Unset, PValue::Scalar))
        }
        None => Ok(PValue::Unset),
    }
}

/// Assigns the default value to the variable and returns it.
fn assign_default(host: &mut dyn Host, exp: &ParamExp, word: &Word) -> Flow<String> {
    let text = expand_word(host, word)?;
    let special = exp.name.chars().all(|c| c.is_ascii_digit()) || !is_valid_name(&exp.name);
    if special {
        host.state()
            .report(&format!("{}: cannot assign in this way", label(exp)));
        return Err(Interrupt::Discard(1));
    }
    match &exp.subscript {
        None => {
            assign_scalar(host, &exp.name, text.clone(), false)?;
        }
        Some(Subscript::Index(subscript)) => {
            let key = expand_word(host, subscript)?;
            assign_element(host, &exp.name, &key, text.clone(), false)?;
        }
        Some(_) => {
            host.state()
                .report(&format!("{}: bad array subscript", exp.name));
            return Err(Interrupt::Discard(1));
        }
    }
    Ok(text)
}

/// Raises the error of the expansion with the message word.
fn raise_error(host: &mut dyn Host, exp: &ParamExp, word: &Word, colon: bool) -> Flow<Interrupt> {
    let message = expand_word(host, word)?;
    let message = if message.is_empty() {
        if colon {
            "parameter null or not set".to_owned()
        } else {
            "parameter not set".to_owned()
        }
    } else {
        message
    };
    let state = host.state();
    let name = label(exp);
    let name = name.strip_prefix('$').unwrap_or(&name);
    state.report(&format!("{name}: {message}"));
    Ok(fatal(state))
}

/// Compiles the word into the pattern.
fn compile(host: &mut dyn Host, word: &Word) -> Flow<Pattern> {
    let text = expand_pattern(host, word)?;
    let extglob = host.state().options.shopt("extglob");
    Ok(Pattern::parse(&text, extglob, false))
}

/// Removes the matching prefix from the text.
fn trim_prefix(text: &str, pattern: &Pattern, longest: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    match pattern.prefix_length(&chars, longest) {
        Some(length) => chars.get(length..).unwrap_or_default().iter().collect(),
        None => text.to_owned(),
    }
}

/// Removes the matching suffix from the text.
fn trim_suffix(text: &str, pattern: &Pattern, longest: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    match pattern.suffix_start(&chars, longest) {
        Some(start) => chars.get(..start).unwrap_or_default().iter().collect(),
        None => text.to_owned(),
    }
}

/// Substitutes `&` in the replacement with the matched text; `\&` is a literal `&`.
fn substitute_ampersand(replacement: &str, matched: &str) -> String {
    let mut result = String::new();
    let mut chars = replacement.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'&') => {
                result.push('&');
                chars.next();
            }
            '\\' if chars.peek() == Some(&'\\') => {
                result.push('\\');
                chars.next();
            }
            '&' => result.push_str(matched),
            other => result.push(other),
        }
    }
    result
}

/// Replaces the matches of the pattern in the text.
fn replace(
    text: &str,
    pattern: &Pattern,
    pattern_text: &str,
    replacement: &str,
    all: bool,
    anchor: ReplaceAnchor,
    patsub: bool,
) -> String {
    let chars: Vec<char> = text.chars().collect();
    let render = |matched: &[char]| {
        if patsub {
            substitute_ampersand(replacement, &matched.iter().collect::<String>())
        } else {
            replacement.to_owned()
        }
    };
    match anchor {
        ReplaceAnchor::Start => match pattern.prefix_length(&chars, true) {
            Some(length) => {
                let mut result = render(chars.get(..length).unwrap_or_default());
                result.extend(chars.get(length..).unwrap_or_default());
                result
            }
            None => text.to_owned(),
        },
        ReplaceAnchor::End => match pattern.suffix_start(&chars, true) {
            Some(start) => {
                let mut result: String = chars.get(..start).unwrap_or_default().iter().collect();
                result.push_str(&render(chars.get(start..).unwrap_or_default()));
                result
            }
            None => text.to_owned(),
        },
        ReplaceAnchor::None => {
            if pattern_text.is_empty() {
                return text.to_owned();
            }
            let mut result = String::new();
            let mut position = 0;
            while let Some((start, end)) = pattern.find(&chars, position) {
                result.extend(chars.get(position..start).unwrap_or_default());
                result.push_str(&render(chars.get(start..end).unwrap_or_default()));
                position = end;
                if !all {
                    break;
                }
            }
            result.extend(chars.get(position..).unwrap_or_default());
            result
        }
    }
}

/// Converts a character to upper case; outside a UTF-8 locale only the ASCII
/// letters change.
fn push_upper(result: &mut String, c: char, utf8: bool) {
    if utf8 {
        result.extend(c.to_uppercase());
    } else {
        result.push(c.to_ascii_uppercase());
    }
}

/// Converts a character to lower case; outside a UTF-8 locale only the ASCII
/// letters change.
fn push_lower(result: &mut String, c: char, utf8: bool) {
    if utf8 {
        result.extend(c.to_lowercase());
    } else {
        result.push(c.to_ascii_lowercase());
    }
}

/// Changes the case of the text.
fn change_case(
    text: &str,
    upper: bool,
    all: bool,
    pattern: Option<&Pattern>,
    utf8: bool,
) -> String {
    let mut result = String::with_capacity(text.len());
    for (index, c) in text.chars().enumerate() {
        let eligible =
            (all || index == 0) && pattern.is_none_or(|compiled| compiled.matches(&c.to_string()));
        if !eligible {
            result.push(c);
        } else if upper {
            push_upper(&mut result, c, utf8);
        } else {
            push_lower(&mut result, c, utf8);
        }
    }
    result
}

/// Swaps the case of the first or of every character that the pattern allows.
fn toggle_case(text: &str, all: bool, pattern: Option<&Pattern>, utf8: bool) -> String {
    let mut result = String::with_capacity(text.len());
    for (index, c) in text.chars().enumerate() {
        let eligible =
            (all || index == 0) && pattern.is_none_or(|compiled| compiled.matches(&c.to_string()));
        if !eligible {
            result.push(c);
        } else if c.is_uppercase() {
            push_lower(&mut result, c, utf8);
        } else {
            push_upper(&mut result, c, utf8);
        }
    }
    result
}

/// Capitalizes the first character of the text.
fn capitalize_first(text: &str, utf8: bool) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => {
            let mut result = String::new();
            push_upper(&mut result, first, utf8);
            result.push_str(chars.as_str());
            result
        }
        None => String::new(),
    }
}

/// Evaluates the word as an arithmetic expression.
fn evaluate_word(host: &mut dyn Host, word: &Word, prefix: &str) -> Flow<i64> {
    let text = expand_word(host, word)?;
    arithmetic_prefixed(host, &text, prefix)
}

/// Builds the interrupt for the invalid substring expression.
fn substring_error(host: &mut dyn Host, length: Option<i64>) -> Interrupt {
    host.state().report(&format!(
        "{}: substring expression < 0",
        length.unwrap_or_default()
    ));
    Interrupt::Discard(1)
}

/// Extracts the substring of the value.
fn substring(
    host: &mut dyn Host,
    exp: &ParamExp,
    value: PValue,
    offset: &Word,
    length: Option<&Word>,
) -> Flow<Out> {
    let prefix = format!("{}: ", label(exp));
    let prefix = prefix.strip_prefix('$').unwrap_or(&prefix).to_owned();
    let offset = evaluate_word(host, offset, &prefix)?;
    let length = match length {
        Some(word) => Some(evaluate_word(host, word, &prefix)?),
        None => None,
    };
    let arg0 = host.state().arg0.clone();
    match value {
        PValue::Unset => Ok(Out::Nothing),
        PValue::Scalar(text) if !host.state().locale_is_utf8() && !text.is_ascii() => {
            // Outside a UTF-8 locale a character is a byte.
            let bytes = text.as_bytes();
            match slice_bounds(bytes.len(), offset, length) {
                Bounds::Range(start, end) => Ok(Out::Text(
                    String::from_utf8_lossy(bytes.get(start..end).unwrap_or_default()).into_owned(),
                )),
                Bounds::Empty => Ok(Out::Text(String::new())),
                Bounds::Negative => Err(substring_error(host, length)),
            }
        }
        PValue::Scalar(text) => {
            let chars: Vec<char> = text.chars().collect();
            match slice_bounds(chars.len(), offset, length) {
                Bounds::Range(start, end) => Ok(Out::Text(
                    chars.get(start..end).unwrap_or_default().iter().collect(),
                )),
                Bounds::Empty => Ok(Out::Text(String::new())),
                Bounds::Negative => Err(substring_error(host, length)),
            }
        }
        PValue::List { values, at } => {
            let positional = exp.name == "@" || exp.name == "*";
            // The offset into an indexed array is an index: the slice starts at
            // the first element whose index is not below it.
            let indexed = if positional {
                None
            } else {
                match host
                    .state()
                    .vars
                    .get(&exp.name)
                    .and_then(|variable| variable.value.as_ref())
                {
                    Some(Value::Indexed(map)) => Some(map.clone()),
                    _ => None,
                }
            };
            if let Some(map) = indexed {
                let last = map.keys().next_back().copied().unwrap_or(-1);
                let start = if offset < 0 {
                    last + 1 + offset
                } else {
                    offset
                };
                if length.is_some_and(|count| count < 0) {
                    return Err(substring_error(host, length));
                }
                let take = length.map_or(usize::MAX, |count| usize::try_from(count).unwrap_or(0));
                let chosen: Vec<String> = if start < 0 {
                    Vec::new()
                } else {
                    map.range(start..)
                        .take(take)
                        .map(|(_, v)| v.clone())
                        .collect()
                };
                return Ok(Out::List { values: chosen, at });
            }
            let items: Vec<String> = if positional {
                let mut all = vec![arg0];
                all.extend(values);
                all
            } else {
                values
            };
            match slice_bounds(items.len(), offset, length) {
                Bounds::Range(start, end) => Ok(Out::List {
                    values: items.get(start..end).unwrap_or_default().to_vec(),
                    at,
                }),
                Bounds::Empty => Ok(Out::List {
                    values: Vec::new(),
                    at,
                }),
                Bounds::Negative => Err(substring_error(host, length)),
            }
        }
    }
}

enum Bounds {
    Range(usize, usize),
    Empty,
    Negative,
}

/// Computes the bounds of the slice.
fn slice_bounds(len: usize, offset: i64, length: Option<i64>) -> Bounds {
    let size = i64::try_from(len).unwrap_or(i64::MAX);
    let start = if offset < 0 { size + offset } else { offset };
    if start < 0 || start > size {
        return Bounds::Empty;
    }
    let end = match length {
        None => size,
        Some(count) if count >= 0 => start.saturating_add(count).min(size),
        Some(count) => size + count,
    };
    if end < start {
        return if length.is_some_and(|count| count < 0) {
            Bounds::Negative
        } else {
            Bounds::Empty
        };
    }
    match (usize::try_from(start), usize::try_from(end)) {
        (Ok(start), Ok(end)) => Bounds::Range(start, end),
        _ => Bounds::Empty,
    }
}

/// Writes the elements of an array assignment as the text `name=(...)` that
/// the parser reads back as the same assignment.
pub(super) fn encode_array(name: &str, append: bool, pairs: &[(Option<String>, String)]) -> String {
    let items: Vec<String> = pairs
        .iter()
        .map(|(key, value)| match key {
            Some(key) => format!("[{}]={}", quote_key(key), quote_for_reuse(value)),
            None => quote_for_reuse(value),
        })
        .collect();
    let operator = if append { "+=" } else { "=" };
    format!("{name}{operator}({})", items.join(" "))
}

/// Quotes `text` so that the shell reads it back as the same text.
pub(crate) fn quote_for_reuse(text: &str) -> String {
    if text.chars().any(char::is_control) {
        let mut result = String::from("$'");
        for c in text.chars() {
            match c {
                '\'' => result.push_str("\\'"),
                '\\' => result.push_str("\\\\"),
                '\n' => result.push_str("\\n"),
                '\t' => result.push_str("\\t"),
                '\r' => result.push_str("\\r"),
                '\u{1b}' => result.push_str("\\E"),
                c if c.is_control() => result.push_str(&format!("\\{:03o}", u32::from(c))),
                other => result.push(other),
            }
        }
        result.push('\'');
        result
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// Returns the attribute flags of the variable.
fn attribute_flags(state: &State, name: &str) -> String {
    let Some(variable) = state.vars.get(name) else {
        return String::new();
    };
    let mut flags = String::new();
    match variable.value {
        Some(Value::Indexed(_)) => flags.push('a'),
        Some(Value::Assoc(_)) => flags.push('A'),
        _ => {}
    }
    for (letter, on) in [
        ('i', variable.integer),
        ('n', variable.nameref),
        ('r', variable.readonly),
        ('t', variable.trace),
        ('x', variable.exported),
        ('c', variable.capitalize),
        ('l', variable.lower),
        ('u', variable.upper),
    ] {
        if on {
            flags.push(letter);
        }
    }
    flags
}

/// Quotes the text with double quotes.
fn double_quote(text: &str) -> String {
    let mut result = String::from("\"");
    for c in text.chars() {
        if matches!(c, '"' | '\\' | '$' | '`') {
            result.push('\\');
        }
        result.push(c);
    }
    result.push('"');
    result
}

/// Returns the assignment form of the variable.
fn assignment_form(state: &State, name: &str, whole_array: bool) -> Option<String> {
    let variable = state.vars.get(name)?;
    let value = variable.value.as_ref()?;
    let flags = attribute_flags(state, name);
    let body = match value {
        Value::Scalar(text) => format!("{name}={}", quote_for_reuse(text)),
        element if !whole_array => match element.scalar() {
            Some(text) => format!("{name}={}", quote_for_reuse(text)),
            None => name.to_owned(),
        },
        Value::Indexed(map) => {
            let items: Vec<String> = map
                .iter()
                .map(|(index, text)| format!("[{index}]={}", double_quote(text)))
                .collect();
            format!("{name}=({})", items.join(" "))
        }
        Value::Assoc(pairs) => {
            let items: Vec<String> = crate::vars::assoc_in_order(pairs)
                .into_iter()
                .map(|(key, text)| format!("[{}]={}", quote_key(key), double_quote(text)))
                .collect();
            format!("{name}=({} )", items.join(" "))
        }
    };
    Some(if flags.is_empty() {
        body
    } else {
        format!("declare -{flags} {body}")
    })
}

/// Quotes the key of the array when it is required.
fn quote_key(key: &str) -> String {
    if key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        key.to_owned()
    } else {
        double_quote(key)
    }
}

/// Returns the keys and the values of the array as words.
fn key_value_words(state: &State, exp: &ParamExp, quote_values: bool) -> Option<Vec<String>> {
    let variable = state.vars.get(&exp.name)?;
    let value = variable.value.as_ref()?;
    let keys = value.keys();
    let values = value.values();
    let mut words = Vec::new();
    for (key, element) in keys.iter().zip(values.iter()) {
        words.push(quote_key(key));
        words.push(if quote_values {
            double_quote(element)
        } else {
            element.clone()
        });
    }
    Some(words)
}

/// Applies the transformation of the kind to the value.
fn transform(host: &mut dyn Host, exp: &ParamExp, value: PValue, kind: char) -> Flow<Out> {
    let out = match kind {
        'Q' => map_text(value, quote_for_reuse),
        'E' => map_text(value, |text| {
            let chars: Vec<char> = text.chars().collect();
            ansic::decode(&chars, 0, false).map_or_else(|| text.to_owned(), |(decoded, _)| decoded)
        }),
        'P' => {
            let state: &State = host.state();
            map_text(value, |text| prompt::expand(state, text))
        }
        'U' => {
            let utf8 = host.state().locale_is_utf8();
            map_text(value, |text| change_case(text, true, true, None, utf8))
        }
        'L' => {
            let utf8 = host.state().locale_is_utf8();
            map_text(value, |text| change_case(text, false, true, None, utf8))
        }
        'u' => {
            let utf8 = host.state().locale_is_utf8();
            map_text(value, |text| capitalize_first(text, utf8))
        }
        'a' => {
            if host.state().vars.get(&exp.name).is_none() {
                Out::Nothing
            } else {
                Out::Text(attribute_flags(host.state(), &exp.name))
            }
        }
        'A' => match assignment_form(
            host.state(),
            &exp.name,
            matches!(exp.subscript, Some(Subscript::At | Subscript::Star)),
        ) {
            Some(text) => Out::Text(text),
            None => Out::Nothing,
        },
        'K' | 'k' => {
            let quoted_values = kind == 'K';
            let array = matches!(exp.subscript, Some(Subscript::At | Subscript::Star));
            match (array, key_value_words(host.state(), exp, quoted_values)) {
                (true, Some(words)) if kind == 'K' => {
                    let mut text = words.join(" ");
                    let assoc = matches!(
                        host.state()
                            .vars
                            .get(&exp.name)
                            .and_then(|variable| variable.value.as_ref()),
                        Some(Value::Assoc(_))
                    );
                    if assoc {
                        text.push(' ');
                    }
                    Out::Text(text)
                }
                (true, Some(words)) => Out::List {
                    values: words,
                    at: true,
                },
                _ => map_text(value, quote_for_reuse),
            }
        }
        _ => {
            let subscript = match &exp.subscript {
                Some(Subscript::At) => "[@]".to_owned(),
                Some(Subscript::Star) => "[*]".to_owned(),
                Some(Subscript::Index(word)) => {
                    format!("[{}]", word.static_text().unwrap_or_default())
                }
                None => String::new(),
            };
            host.state().report(&format!(
                "${{{}{subscript}@{kind}}}: bad substitution",
                exp.name
            ));
            return Err(fatal(host.state()));
        }
    };
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{
        Bounds, capitalize_first, change_case, quote_for_reuse, replace, slice_bounds,
        substitute_ampersand, trim_prefix, trim_suffix,
    };
    use crate::ast::ReplaceAnchor;
    use crate::pattern::Pattern;

    /// Parses the text into the pattern for the tests.
    fn pattern(text: &str) -> Pattern {
        Pattern::parse(text, true, false)
    }

    /// Covers the case: trims by shortest and longest match.
    #[test]
    fn trims_by_shortest_and_longest_match() {
        assert_eq!(trim_prefix("a/b/c", &pattern("*/"), false), "b/c");
        assert_eq!(trim_prefix("a/b/c", &pattern("*/"), true), "c");
        assert_eq!(trim_suffix("a/b/c", &pattern("/*"), false), "a/b");
        assert_eq!(trim_suffix("a/b/c", &pattern("/*"), true), "a");
        assert_eq!(trim_prefix("abc", &pattern("x*"), true), "abc");
    }

    /// Covers the case: replaces with anchors and ampersand.
    #[test]
    fn replaces_with_anchors_and_ampersand() {
        let p = pattern("b");
        assert_eq!(
            replace("abcb", &p, "b", "X", false, ReplaceAnchor::None, false),
            "aXcb"
        );
        assert_eq!(
            replace("abcb", &p, "b", "X", true, ReplaceAnchor::None, false),
            "aXcX"
        );
        assert_eq!(
            replace("abcb", &p, "b", "[&]", true, ReplaceAnchor::None, true),
            "a[b]c[b]"
        );
        assert_eq!(
            replace(
                "abcb",
                &pattern("a"),
                "a",
                "X",
                false,
                ReplaceAnchor::Start,
                false
            ),
            "Xbcb"
        );
        assert_eq!(
            replace("abcb", &p, "b", "X", false, ReplaceAnchor::End, false),
            "abcX"
        );
        assert_eq!(
            replace(
                "abc",
                &pattern(""),
                "",
                "X",
                true,
                ReplaceAnchor::None,
                false
            ),
            "abc"
        );
        assert_eq!(substitute_ampersand("a\\&b&", "M"), "a&bM");
    }

    /// Covers the case: changes case of selected characters.
    #[test]
    fn changes_case_of_selected_characters() {
        assert_eq!(change_case("hello", true, false, None, true), "Hello");
        assert_eq!(change_case("hello", true, true, None, true), "HELLO");
        assert_eq!(change_case("hé", true, true, None, false), "Hé");
        assert_eq!(
            change_case("hello", true, true, Some(&pattern("[el]")), true),
            "hELLo"
        );
        assert_eq!(capitalize_first("abc", true), "Abc");
    }

    /// Covers the case: computes slice bounds.
    #[test]
    fn computes_slice_bounds() {
        assert!(matches!(slice_bounds(6, 2, None), Bounds::Range(2, 6)));
        assert!(matches!(slice_bounds(6, 1, Some(3)), Bounds::Range(1, 4)));
        assert!(matches!(slice_bounds(6, -2, None), Bounds::Range(4, 6)));
        assert!(matches!(slice_bounds(6, 0, Some(-1)), Bounds::Range(0, 5)));
        assert!(matches!(slice_bounds(6, 9, None), Bounds::Empty));
        assert!(matches!(slice_bounds(6, -9, None), Bounds::Empty));
        assert!(matches!(slice_bounds(6, 4, Some(-3)), Bounds::Negative));
    }

    /// Covers the case: quotes for reuse.
    #[test]
    fn quotes_for_reuse() {
        assert_eq!(quote_for_reuse("a b"), "'a b'");
        assert_eq!(quote_for_reuse("it's"), "'it'\\''s'");
        assert_eq!(quote_for_reuse("a\nb"), "$'a\\nb'");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
