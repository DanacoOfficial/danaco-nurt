// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-modules::requires
// Responsibility:   Reader of the #requires statements of scripts and modules.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reader of the `#requires` statements of scripts and modules.
//!
//! A `#requires` line has the form
//! `#requires -Version 7.0 -PSEdition Core -Modules A, @{ModuleName='B'; ModuleVersion='1.2'}`.
//! [`parse_requires`] collects the lines of a source text into
//! [`Requirements`]; the runtime passes `modules` to the module loader and
//! checks the other fields itself.

use nurt_ps_runtime::module::ModuleSpec;

use crate::manifest::{ManifestError, parse_manifest_data, spec_from_value};
use crate::version::ModuleVersion;

/// The requirements of a script: the union of its `#requires` lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Requirements {
    /// `-Modules`: modules that must load before the script runs.
    pub modules: Vec<ModuleSpec>,
    /// `-Version`: the lowest PowerShell version, as written.
    pub version: Option<String>,
    /// `-PSEdition`: the editions the script runs on.
    pub editions: Vec<String>,
    /// `-RunAsAdministrator`.
    pub run_as_administrator: bool,
}

/// Collects the `#requires` lines of `source`.
///
/// # Errors
///
/// A [`ManifestError`] with the line of the first `#requires` statement that
/// has an unknown parameter, a missing value or an invalid module entry.
pub fn parse_requires(source: &str) -> Result<Requirements, ManifestError> {
    let mut requirements = Requirements::default();
    for (index, line) in source.lines().enumerate() {
        let trimmed = line.trim_start();
        let Some(prefix) = trimmed.get(..9) else {
            continue;
        };
        if !prefix.eq_ignore_ascii_case("#requires") {
            continue;
        }
        let rest = &trimmed[9..];
        if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
            continue;
        }
        parse_arguments(rest, &mut requirements).map_err(|mut error| {
            error.line = index + 1;
            error
        })?;
    }
    Ok(requirements)
}

/// Creates the error with the message and no line.
fn error(message: impl Into<String>) -> ManifestError {
    ManifestError {
        line: 0,
        message: message.into(),
    }
}

/// Returns the position of the first non-blank character from the position.
fn skip_spaces(chars: &[char], mut at: usize) -> usize {
    while chars.get(at).is_some_and(|c| c.is_whitespace()) {
        at += 1;
    }
    at
}

/// Parses the arguments of a `#requires` line into the requirements.
fn parse_arguments(rest: &str, out: &mut Requirements) -> Result<(), ManifestError> {
    let chars: Vec<char> = rest.chars().collect();
    let mut at = skip_spaces(&chars, 0);
    while let Some(&current) = chars.get(at) {
        if current != '-' {
            return Err(error(
                "a parameter such as -Modules or -Version is expected",
            ));
        }
        at += 1;
        let start = at;
        while chars.get(at).is_some_and(|c| c.is_alphanumeric()) {
            at += 1;
        }
        let name: String = chars
            .get(start..at)
            .unwrap_or_default()
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
        at = match name.as_str() {
            "modules" => read_modules(&chars, at, &mut out.modules)?,
            "version" => {
                let (token, next) = read_token(&chars, at)?;
                if ModuleVersion::parse_lenient(&token).is_none() {
                    return Err(error(format!("'{token}' is not a valid version")));
                }
                out.version = Some(token);
                next
            }
            "psedition" | "pseditions" => {
                let (tokens, next) = read_list(&chars, at)?;
                out.editions.extend(tokens);
                next
            }
            "runasadministrator" => {
                out.run_as_administrator = true;
                at
            }
            "shellid" | "assembly" => read_list(&chars, at)?.1,
            other => return Err(error(format!("the parameter -{other} is not known"))),
        };
        at = skip_spaces(&chars, at);
    }
    Ok(())
}

/// Reads one value: a quoted string, or text up to a blank or a comma.
fn read_token(chars: &[char], from: usize) -> Result<(String, usize), ManifestError> {
    let mut at = skip_spaces(chars, from);
    let Some(&first) = chars.get(at) else {
        return Err(error("a value is expected"));
    };
    if first == '\'' || first == '"' {
        at += 1;
        let start = at;
        while chars.get(at).is_some_and(|c| *c != first) {
            at += 1;
        }
        if at >= chars.len() {
            return Err(error("the quoted value is not closed"));
        }
        let quoted = chars.get(start..at).unwrap_or_default();
        return Ok((quoted.iter().collect(), at + 1));
    }
    let start = at;
    while chars
        .get(at)
        .is_some_and(|c| !c.is_whitespace() && *c != ',')
    {
        at += 1;
    }
    if start == at {
        return Err(error("a value is expected"));
    }
    let token = chars.get(start..at).unwrap_or_default();
    Ok((token.iter().collect(), at))
}

/// Reads values separated by commas.
fn read_list(chars: &[char], from: usize) -> Result<(Vec<String>, usize), ManifestError> {
    let mut values = Vec::new();
    let mut at = from;
    loop {
        let (token, next) = read_token(chars, at)?;
        values.push(token);
        at = skip_spaces(chars, next);
        if chars.get(at) == Some(&',') {
            at += 1;
        } else {
            return Ok((values, at));
        }
    }
}

/// The index after the `}` that closes the `{` at `open`, skipping quoted
/// text.
fn closing_brace(chars: &[char], open: usize) -> Result<usize, ManifestError> {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    for (offset, &c) in chars.get(open..).unwrap_or_default().iter().enumerate() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '\'' || c == '"' => quote = Some(c),
            None if c == '{' => depth += 1,
            None if c == '}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(open + offset + 1);
                }
            }
            None => {}
        }
    }
    Err(error("the hashtable of -Modules is not closed"))
}

/// Reads the module specifications from the position and returns the position after them.
fn read_modules(
    chars: &[char],
    from: usize,
    modules: &mut Vec<ModuleSpec>,
) -> Result<usize, ManifestError> {
    let mut at = from;
    loop {
        at = skip_spaces(chars, at);
        if chars.get(at) == Some(&'@') && chars.get(at + 1) == Some(&'{') {
            let end = closing_brace(chars, at + 1)?;
            let text: String = chars.get(at..end).unwrap_or_default().iter().collect();
            let table = parse_manifest_data(&text)?;
            modules.push(spec_from_value(&table, "#requires -Modules")?);
            at = end;
        } else {
            let (name, next) = read_token(chars, at)?;
            modules.push(ModuleSpec {
                name,
                ..ModuleSpec::default()
            });
            at = next;
        }
        at = skip_spaces(chars, at);
        if chars.get(at) == Some(&',') {
            at += 1;
        } else {
            return Ok(at);
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
