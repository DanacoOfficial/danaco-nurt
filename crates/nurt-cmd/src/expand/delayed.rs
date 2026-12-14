// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::expand::delayed
// Responsibility:   Phase 3 of cmd.exe: delayed expansion of !name! references.
// Dependencies:     env, expand, limits
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Phase 3 of `cmd.exe`: delayed expansion.
//!
//! [`expand_delayed`] replaces `!name!`, `!name:a=b!`, `!name:*a=b!` and
//! `!name:~n,m!` by the value that the variable has when the command runs.
//! The caller applies it to the text of one command after phase 2, and only
//! while delayed expansion is on (`setlocal EnableDelayedExpansion`).
//!
//! The rules are those of `spec/cmd.md` section 3.5:
//!
//! * a text without `!` is returned unchanged, and so a `^` in it is kept;
//! * in a text that holds a `!`, a `^` outside double quotes is removed and
//!   the character after it is literal, so `^!` is a literal `!`; inside
//!   double quotes `^` is literal and `!` is still special;
//! * a `!` without a closing `!` is removed;
//! * a variable that is not defined, or a form that is not valid, gives an
//!   empty text;
//! * the forms with `:` need command extensions.
//!
//! The text that a reference expands to is not scanned again.

use crate::env::{DynamicVariables, Environment};
use crate::expand::{ExpansionError, substitute, substring};
use crate::limits::{MAX_LINE_LENGTH, utf16_length};

/// Expands the delayed references of `text`.
///
/// # Errors
///
/// Returns [`ExpansionError::LineTooLong`] when the expanded text is longer
/// than [`MAX_LINE_LENGTH`] UTF-16 code units.
///
/// # Examples
///
/// ```
/// use nurt_cmd::env::{Environment, NoDynamicVariables};
/// use nurt_cmd::expand::expand_delayed;
///
/// let mut environment = Environment::new();
/// environment.set("x", "abc").unwrap();
/// let text = "!x! !x:b=B! !x:~1,1! ^! !missing!.";
/// let expanded = expand_delayed(text, &environment, &NoDynamicVariables, true).unwrap();
/// assert_eq!(expanded, "abc aBc b ! .");
/// assert_eq!(
///     expand_delayed("100%", &environment, &NoDynamicVariables, true).unwrap(),
///     "100%"
/// );
/// ```
/// The example shows the use of `expand_delayed`.
pub fn expand_delayed(
    text: &str,
    environment: &Environment,
    dynamic: &dyn DynamicVariables,
    extensions: bool,
) -> Result<String, ExpansionError> {
    if !text.contains('!') {
        return Ok(text.to_owned());
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut in_quote = false;
    let mut index = 0;
    while let Some(&current) = chars.get(index) {
        match current {
            '"' => {
                in_quote = !in_quote;
                out.push(current);
                index += 1;
            }
            '^' if !in_quote => {
                if let Some(&escaped) = chars.get(index + 1) {
                    out.push(escaped);
                }
                index += 2;
            }
            '!' => {
                index = expand_reference(&chars, index, environment, dynamic, extensions, &mut out);
            }
            _ => {
                out.push(current);
                index += 1;
            }
        }
    }
    if utf16_length(&out) > MAX_LINE_LENGTH {
        return Err(ExpansionError::LineTooLong);
    }
    Ok(out)
}

/// Expands the reference that opens with the `!` at `start`; returns the
/// index at which scanning continues.
fn expand_reference(
    chars: &[char],
    start: usize,
    environment: &Environment,
    dynamic: &dyn DynamicVariables,
    extensions: bool,
    out: &mut String,
) -> usize {
    let tail = chars.get(start + 1..).unwrap_or_default();
    let Some(distance) = tail.iter().position(|c| *c == '!') else {
        return start + 1;
    };
    let name: String = tail.iter().take(distance).collect();
    if let Some(value) = resolve(&name, environment, dynamic, extensions) {
        out.push_str(&value);
    }
    start + distance + 2
}

/// Value of the text between two exclamation marks: a variable, a variable
/// with a substitution or a variable with a substring.
fn resolve(
    name: &str,
    environment: &Environment,
    dynamic: &dyn DynamicVariables,
    extensions: bool,
) -> Option<String> {
    if let Some(value) = environment.lookup(name, dynamic) {
        return Some(value);
    }
    if !extensions {
        return None;
    }
    let (variable, spec) = name.split_once(':')?;
    let value = environment.lookup(variable, dynamic)?;
    match spec.strip_prefix('~') {
        Some(range) => substring(&value, range),
        None => substitute(&value, spec),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
