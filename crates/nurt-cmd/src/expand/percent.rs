// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::expand::percent
// Responsibility:   Percent expansion of a line: %%, %1, %*, %~f1, %x%, %x:a=b%, %x:~n,m%.
// Dependencies:     env, expand, limits, modifiers, substring
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Percent expansion of a line.

use crate::expand::modifiers::{apply_modifiers, parse_reference};
use crate::expand::substring::{substitute, substring};
use crate::expand::{ExpansionContext, ExpansionError, ExpansionMode};
use crate::limits::{MAX_LINE_LENGTH, utf16_length};

/// Expands the percent references of `line`.
///
/// A line that holds several physical lines separated by `\n` (a block of a
/// batch file) is expanded line by line: a `%` never pairs with a `%` of
/// another line, and the limit of [`MAX_LINE_LENGTH`] applies to each line.
///
/// In [`ExpansionMode::Batch`]:
///
/// * `%%` gives `%`;
/// * `%0` to `%9` give the argument of the frame, or nothing;
/// * `%*` gives all arguments;
/// * `%~modifiersN` applies the modifiers to argument `N` (command
///   extensions only);
/// * `%name%` gives the value of the variable, or nothing when it is
///   undefined;
/// * `%name:a=b%` and `%name:*a=b%` substitute text and `%name:~n,m%` takes
///   a substring (command extensions only);
/// * a `%` without a partner on its line is removed.
///
/// In [`ExpansionMode::Interactive`] only the references to defined
/// variables are replaced; everything else, including `%%`, `%1` and
/// references to undefined variables, stays unchanged.
///
/// The text that a reference expands to is not scanned again.
///
/// # Errors
///
/// Returns [`ExpansionError::LineTooLong`] when an expanded line is longer
/// than [`MAX_LINE_LENGTH`] UTF-16 code units.
///
/// # Examples
///
/// ```
/// use nurt_cmd::env::{Environment, NoDynamicVariables};
/// use nurt_cmd::expand::paths::VirtualPathQuery;
/// use nurt_cmd::expand::{ExpansionContext, expand_percent};
///
/// let mut environment = Environment::new();
/// environment.set("name", "world").unwrap();
/// let paths = VirtualPathQuery::new("C:\\work");
/// let context = ExpansionContext::batch(&environment, &NoDynamicVariables, &paths);
/// let expanded = expand_percent("echo %name% 100%% %missing%|", &context).unwrap();
/// assert_eq!(expanded, "echo world 100% |");
/// ```
/// The example shows the use of `expand_percent`.
pub fn expand_percent(
    line: &str,
    context: &ExpansionContext<'_>,
) -> Result<String, ExpansionError> {
    let mut result = String::with_capacity(line.len());
    for (index, segment) in line.split('\n').enumerate() {
        if index > 0 {
            result.push('\n');
        }
        let expanded = expand_segment(segment, context);
        if utf16_length(&expanded) > MAX_LINE_LENGTH {
            return Err(ExpansionError::LineTooLong);
        }
        result.push_str(&expanded);
    }
    Ok(result)
}

/// Expands one physical line.
fn expand_segment(segment: &str, context: &ExpansionContext<'_>) -> String {
    let chars: Vec<char> = segment.chars().collect();
    let mut out = String::with_capacity(segment.len());
    let mut index = 0;
    while let Some(&current) = chars.get(index) {
        if current == '%' {
            index = expand_at(&chars, index, context, &mut out);
        } else {
            out.push(current);
            index += 1;
        }
    }
    out
}

/// Expands the reference that starts with the `%` at `index`; returns the
/// index at which scanning continues.
fn expand_at(
    chars: &[char],
    index: usize,
    context: &ExpansionContext<'_>,
    out: &mut String,
) -> usize {
    match expand_batch_reference(chars, index, context, out) {
        Some(next) => next,
        None => expand_variable(chars, index, context, out),
    }
}

/// Expands `%%`, `%0` to `%9`, `%*` and `%~...` of a batch file line.
/// Returns `None` when the text at `index` is none of them.
fn expand_batch_reference(
    chars: &[char],
    index: usize,
    context: &ExpansionContext<'_>,
    out: &mut String,
) -> Option<usize> {
    if context.mode != ExpansionMode::Batch {
        return None;
    }
    match *chars.get(index + 1)? {
        '%' => {
            out.push('%');
            Some(index + 2)
        }
        '*' => {
            out.push_str(context.all_arguments);
            Some(index + 2)
        }
        digit if digit.is_ascii_digit() => {
            out.push_str(argument(context, digit));
            Some(index + 2)
        }
        '~' if context.extensions => expand_modified_argument(chars, index, context, out),
        _ => None,
    }
}

/// Text of argument `digit` of the frame, empty when it is missing.
fn argument<'a>(context: &ExpansionContext<'a>, digit: char) -> &'a str {
    let position = digit.to_digit(10).map_or(0, |value| value as usize);
    context.arguments.get(position).map_or("", String::as_str)
}

/// Expands `%~modifiersN` at `index`; `None` when it is not a valid
/// reference, in which case the text is read as a variable reference.
fn expand_modified_argument(
    chars: &[char],
    index: usize,
    context: &ExpansionContext<'_>,
    out: &mut String,
) -> Option<usize> {
    let rest: String = chars.get(index + 2..)?.iter().collect();
    let reference = parse_reference(&rest, &|c| c.is_ascii_digit())?;
    out.push_str(&apply_modifiers(
        argument(context, reference.target),
        &reference.modifiers,
        context.paths,
        context.environment,
        context.dynamic,
    ));
    Some(index + 2 + reference.length)
}

/// Expands `%name%` at `index`; returns the index at which scanning
/// continues.
fn expand_variable(
    chars: &[char],
    index: usize,
    context: &ExpansionContext<'_>,
    out: &mut String,
) -> usize {
    let batch = context.mode == ExpansionMode::Batch;
    let Some(distance) = chars
        .get(index + 1..)
        .and_then(|rest| rest.iter().position(|c| *c == '%'))
    else {
        if !batch {
            out.push('%');
        }
        return index + 1;
    };
    let close = index + 1 + distance;
    let name: String = chars
        .get(index + 1..close)
        .unwrap_or_default()
        .iter()
        .collect();
    match resolve(&name, context) {
        Some(value) => {
            out.push_str(&value);
            close + 1
        }
        None if batch => close + 1,
        None => {
            out.push('%');
            index + 1
        }
    }
}

/// Value of the text between two percent signs: a variable, a variable with
/// a substitution or a variable with a substring.
fn resolve(name: &str, context: &ExpansionContext<'_>) -> Option<String> {
    if let Some(value) = context.environment.lookup(name, context.dynamic) {
        return Some(value);
    }
    if !context.extensions {
        return None;
    }
    let (variable, spec) = name.split_once(':')?;
    let value = context.environment.lookup(variable, context.dynamic)?;
    match spec.strip_prefix('~') {
        Some(range) => substring(&value, range),
        None => substitute(&value, spec),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
