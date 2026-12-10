// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::read
// Responsibility:   The builtins `read`, `mapfile` and `getopts`.
// Dependencies:     expand, shell, sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The builtins `read`, `mapfile` and `getopts`.

use std::collections::BTreeMap;

use super::{assign_reference, invalid_option, is_valid_reference, print_usage};
use crate::dialect::Dialect;
use crate::expand::quote_for_reuse;
use crate::flow::Flow;
use crate::runtime::shell::Shell;
use crate::runtime::sys;
use crate::vars::Value;

/// The status of `read` after a timeout.
const TIMEOUT_STATUS: i32 = 142;

/// A character of the input and whether a backslash quoted it.
type Unit = (char, bool);

struct ReadOptions {
    raw: bool,
    array: Option<String>,
    delimiter: Option<u8>,
    count: Option<usize>,
    exact: bool,
    prompt: Option<String>,
    timeout: Option<f64>,
    fd: i32,
}

/// Parses the options of the read builtin.
fn parse_read_options<'a>(
    shell: &Shell,
    name: &str,
    args: &'a [String],
) -> Result<(ReadOptions, &'a [String]), i32> {
    let mut options = ReadOptions {
        raw: false,
        array: None,
        delimiter: Some(b'\n'),
        count: None,
        exact: false,
        prompt: None,
        timeout: None,
        fd: 0,
    };
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        if argument == "--" {
            index += 1;
            break;
        }
        let Some(letters) = argument.strip_prefix('-') else {
            break;
        };
        if letters.is_empty() {
            break;
        }
        let chars: Vec<char> = letters.chars().collect();
        let mut position = 0;
        while let Some(&letter) = chars.get(position) {
            position += 1;
            let needs_value = matches!(letter, 'a' | 'd' | 'i' | 'n' | 'N' | 'p' | 't' | 'u');
            let value = if needs_value {
                if position < chars.len() {
                    let rest: String = chars.get(position..).unwrap_or_default().iter().collect();
                    position = chars.len();
                    Some(rest)
                } else {
                    index += 1;
                    match args.get(index) {
                        Some(next) => Some(next.clone()),
                        None => {
                            shell.builtin_error(
                                name,
                                &format!("-{letter}: option requires an argument"),
                            );
                            return Err(2);
                        }
                    }
                }
            } else {
                None
            };
            match (letter, value) {
                ('r', None) => options.raw = true,
                ('s' | 'e', None) => {}
                ('a', Some(value)) => options.array = Some(value),
                ('d', Some(value)) => options.delimiter = Some(value.bytes().next().unwrap_or(0)),
                ('i', Some(_)) => {}
                ('n', Some(value)) | ('N', Some(value)) => match value.trim().parse::<usize>() {
                    Ok(count) => {
                        options.count = Some(count);
                        options.exact = letter == 'N';
                    }
                    Err(_) => {
                        shell.builtin_error(name, &format!("{value}: invalid number"));
                        return Err(2);
                    }
                },
                ('p', Some(value)) => options.prompt = Some(value),
                ('t', Some(value)) => match value.trim().parse::<f64>() {
                    Ok(seconds) if seconds >= 0.0 => options.timeout = Some(seconds),
                    _ => {
                        shell.builtin_error(
                            name,
                            &format!("{value}: invalid timeout specification"),
                        );
                        return Err(1);
                    }
                },
                ('u', Some(value)) => match value.trim().parse::<i32>() {
                    Ok(fd) => options.fd = fd,
                    Err(_) => {
                        shell.builtin_error(
                            name,
                            &format!("{value}: invalid file descriptor specification"),
                        );
                        return Err(1);
                    }
                },
                (other, _) => {
                    return Err(invalid_option(shell, name, other));
                }
            }
        }
        index += 1;
    }
    Ok((
        options,
        args.get(index.min(args.len())..).unwrap_or_default(),
    ))
}

/// Reads one record. Returns the units, whether the delimiter ended the
/// record, and whether anything was read.
fn read_record(options: &ReadOptions) -> (Vec<Unit>, bool, bool) {
    let mut units: Vec<Unit> = Vec::new();
    let mut terminated = false;
    let mut any = false;
    let limit = options.count.unwrap_or(usize::MAX);
    let mut taken = 0_usize;
    if options.count == Some(0) {
        return (units, true, false);
    }
    while let Ok(Some(byte)) = sys::read_byte(options.fd) {
        any = true;
        if !options.exact && Some(byte) == options.delimiter {
            terminated = true;
            break;
        }
        // Bash drops NUL bytes from the input silently.
        if byte == 0 {
            continue;
        }
        if !options.raw && byte == b'\\' {
            match sys::read_byte(options.fd) {
                Ok(Some(b'\n')) => continue,
                Ok(Some(next)) => {
                    units.push((char::from(next), true));
                    taken += 1;
                    if taken >= limit {
                        terminated = true;
                        break;
                    }
                    continue;
                }
                Ok(None) | Err(_) => {
                    units.push(('\\', false));
                    break;
                }
            }
        }
        let mut bytes = vec![byte];
        let extra = match byte {
            0xC0..=0xDF => 1,
            0xE0..=0xEF => 2,
            0xF0..=0xF7 => 3,
            _ => 0,
        };
        for _ in 0..extra {
            match sys::read_byte(options.fd) {
                Ok(Some(next)) => bytes.push(next),
                _ => break,
            }
        }
        for c in String::from_utf8_lossy(&bytes).chars() {
            units.push((c, false));
        }
        taken += 1;
        if taken >= limit {
            terminated = true;
            break;
        }
    }
    (units, terminated, any)
}

/// Splits the units into the fields by the separators.
fn split_fields(units: &[Unit], ifs: &str, count: usize) -> Vec<String> {
    let is_space = |c: char| matches!(c, ' ' | '\t' | '\n') && ifs.contains(c);
    let is_other = |c: char| ifs.contains(c) && !matches!(c, ' ' | '\t' | '\n');
    let is_unquoted_space = |at: usize| {
        units
            .get(at)
            .is_some_and(|&(c, quoted)| is_space(c) && !quoted)
    };
    let is_unquoted_other = |at: usize| {
        units
            .get(at)
            .is_some_and(|&(c, quoted)| is_other(c) && !quoted)
    };
    let mut fields = Vec::new();
    let mut pos = 0;
    while is_unquoted_space(pos) {
        pos += 1;
    }
    while fields.len() + 1 < count {
        if pos >= units.len() {
            break;
        }
        let mut field = String::new();
        while let Some(&(c, quoted)) = units.get(pos) {
            if !quoted && (is_space(c) || is_other(c)) {
                break;
            }
            field.push(c);
            pos += 1;
        }
        fields.push(field);
        if pos >= units.len() {
            return fields;
        }
        while is_unquoted_space(pos) {
            pos += 1;
        }
        if is_unquoted_other(pos) {
            pos += 1;
            while is_unquoted_space(pos) {
                pos += 1;
            }
        }
    }
    if pos < units.len() || fields.len() + 1 == count {
        let mut end = units.len();
        while end > pos && is_unquoted_space(end - 1) {
            end -= 1;
        }
        // A single delimiter that ends the remainder is dropped; with more
        // delimiters in it the remainder stays as it is.
        let delimiters = units
            .get(pos..end)
            .unwrap_or_default()
            .iter()
            .filter(|(c, quoted)| !quoted && is_other(*c))
            .count();
        if count != usize::MAX && delimiters == 1 && end > pos && is_unquoted_other(end - 1) {
            end -= 1;
            while end > pos && is_unquoted_space(end - 1) {
                end -= 1;
            }
        }
        fields.push(
            units
                .get(pos..end)
                .unwrap_or_default()
                .iter()
                .map(|(c, _)| *c)
                .collect(),
        );
    }
    fields
}

/// Returns all fields of the units.
fn all_fields(units: &[Unit], ifs: &str) -> Vec<String> {
    split_fields(units, ifs, usize::MAX)
}

/// The builtin `read`.
pub(crate) fn read(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (options, names) = match parse_read_options(shell, name, args) {
        Ok(parsed) => parsed,
        Err(status) => return Ok(status),
    };
    if !sys::is_open(options.fd) {
        shell.builtin_error(
            name,
            &format!(
                "{}: invalid file descriptor: Bad file descriptor",
                options.fd
            ),
        );
        return Ok(1);
    }
    for variable in names {
        if !is_valid_reference(variable) {
            shell.builtin_error(name, &format!("`{variable}': not a valid identifier"));
            return Ok(1);
        }
    }
    if let Some(prompt) = &options.prompt
        && sys::isatty(options.fd)
    {
        shell.err_text(prompt);
    }
    if let Some(seconds) = options.timeout {
        let milliseconds = num_traits::AsPrimitive::<i32>::as_(
            (seconds * 1000.0).round().clamp(0.0, f64::from(i32::MAX)),
        );
        if !sys::wait_readable(options.fd, milliseconds) {
            return Ok(if seconds == 0.0 { 1 } else { TIMEOUT_STATUS });
        }
        if seconds == 0.0 {
            return Ok(0);
        }
    }
    let (units, terminated, any) = read_record(&options);
    let status = i32::from(!terminated);
    if !any && units.is_empty() {
        for variable in names {
            assign_reference(shell, variable, String::new(), false)?;
        }
        if names.is_empty() && options.array.is_none() {
            assign_reference(shell, "REPLY", String::new(), false)?;
        }
        if let Some(array) = &options.array {
            shell
                .state
                .vars
                .set_value(array, Value::Indexed(BTreeMap::new()))
                .ok();
        }
        return Ok(1);
    }
    let ifs = shell.state.ifs();
    if let Some(array) = &options.array {
        let fields = if ifs.is_empty() {
            vec![units.iter().map(|(c, _)| *c).collect::<String>()]
        } else {
            all_fields(&units, &ifs)
        };
        let map: BTreeMap<i64, String> = fields
            .into_iter()
            .enumerate()
            .map(|(index, field)| (i64::try_from(index).unwrap_or(0), field))
            .collect();
        shell.state.vars.unset(array).ok();
        if let Err(message) = shell.state.vars.set_value(array, Value::Indexed(map)) {
            shell.builtin_error(name, &message);
            return Ok(1);
        }
        return Ok(status);
    }
    if names.is_empty() {
        let line: String = units.iter().map(|(c, _)| *c).collect();
        assign_reference(shell, "REPLY", line, false)?;
        return Ok(status);
    }
    let values = if ifs.is_empty() {
        vec![units.iter().map(|(c, _)| *c).collect::<String>()]
    } else {
        split_fields(&units, &ifs, names.len())
    };
    for (index, variable) in names.iter().enumerate() {
        let value = values.get(index).cloned().unwrap_or_default();
        if !assign_reference(shell, variable, value, false)? {
            return Ok(1);
        }
    }
    Ok(status)
}

/// The builtins `mapfile` and `readarray`.
pub(crate) fn mapfile(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut delimiter = Some(b'\n');
    let mut count = 0_usize;
    let mut origin: Option<i64> = None;
    let mut skip = 0_usize;
    let mut strip = false;
    let mut fd = 0;
    let mut callback: Option<String> = None;
    let mut quantum = 5000_usize;
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        let Some(letters) = argument.strip_prefix('-') else {
            break;
        };
        if letters.is_empty() {
            break;
        }
        if argument == "--" {
            index += 1;
            break;
        }
        let mut chars = letters.chars();
        while let Some(letter) = chars.next() {
            let rest: String = chars.clone().collect();
            let takes_value = matches!(letter, 'd' | 'n' | 'O' | 's' | 'u' | 'C' | 'c');
            let value = if takes_value {
                if rest.is_empty() {
                    index += 1;
                    match args.get(index) {
                        Some(next) => next.clone(),
                        None => {
                            shell.builtin_error(
                                name,
                                &format!("-{letter}: option requires an argument"),
                            );
                            return Ok(2);
                        }
                    }
                } else {
                    chars = "".chars();
                    rest
                }
            } else {
                String::new()
            };
            match letter {
                't' => strip = true,
                'd' => delimiter = Some(value.bytes().next().unwrap_or(0)),
                'n' => count = value.trim().parse().unwrap_or(0),
                'O' => origin = value.trim().parse().ok(),
                's' => skip = value.trim().parse().unwrap_or(0),
                'u' => fd = value.trim().parse().unwrap_or(0),
                'C' => callback = Some(value),
                'c' => quantum = value.trim().parse().unwrap_or(5000).max(1),
                other => return Ok(invalid_option(shell, name, other)),
            }
        }
        index += 1;
    }
    let array = args
        .get(index)
        .cloned()
        .unwrap_or_else(|| "MAPFILE".to_owned());
    let options = ReadOptions {
        raw: true,
        array: None,
        delimiter,
        count: None,
        exact: false,
        prompt: None,
        timeout: None,
        fd,
    };
    let mut map: BTreeMap<i64, String> = match (
        origin,
        shell.state.vars.get(&array).and_then(|v| v.value.clone()),
    ) {
        (Some(_), Some(Value::Indexed(existing))) => existing,
        _ => BTreeMap::new(),
    };
    let mut position = origin.unwrap_or(0);
    let mut seen = 0_usize;
    let mut stored = 0_usize;
    loop {
        let (units, terminated, any) = read_record(&options);
        if !any {
            break;
        }
        seen += 1;
        if seen > skip {
            let mut line: String = units.iter().map(|(c, _)| *c).collect();
            if terminated && !strip {
                line.push(char::from(delimiter.unwrap_or(b'\n')));
            }
            if let Some(command) = &callback
                && (stored + 1).is_multiple_of(quantum)
            {
                // The callback gets the index of the element and the line.
                let text = format!("{command} {position} {}", quote_for_reuse(&line));
                shell.run_script_text(&text, false)?;
            }
            map.insert(position, line);
            position += 1;
            stored += 1;
            if count != 0 && stored >= count {
                break;
            }
        }
        if !terminated {
            break;
        }
    }
    if let Err(message) = shell.state.vars.set_value(&array, Value::Indexed(map)) {
        shell.builtin_error(name, &message);
        return Ok(1);
    }
    Ok(0)
}

/// The builtin `getopts`.
pub(crate) fn getopts(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    if let Some(option) = args
        .first()
        .and_then(|argument| argument.strip_prefix('-'))
        .and_then(|letters| letters.chars().next())
        .filter(|letter| *letter != '-')
    {
        return Ok(invalid_option(shell, name, option));
    }
    let [optstring, variable_name, params_rest @ ..] = args else {
        if shell.state.dialect == Dialect::Bash {
            print_usage(shell, name);
        } else {
            shell.builtin_error(name, "usage: getopts optstring name [arg ...]");
        }
        return Ok(2);
    };
    if !is_valid_reference(variable_name) {
        shell.builtin_error(name, &format!("`{variable_name}': not a valid identifier"));
        return Ok(1);
    }
    let silent = optstring.starts_with(':');
    // `OPTERR=0` turns the messages off.
    let opterr_off = shell.state.vars.get_scalar("OPTERR").as_deref() == Some("0");
    let spec: String = optstring.trim_start_matches(':').to_owned();
    let variable = variable_name.clone();
    let params: Vec<String> = if !params_rest.is_empty() {
        params_rest.to_vec()
    } else {
        shell.state.positional.clone()
    };
    let mut optind = shell
        .state
        .vars
        .get_scalar("OPTIND")
        .and_then(|text| text.trim().parse::<usize>().ok())
        .unwrap_or(1)
        .max(1);
    shell.state.vars.unset("OPTARG").ok();
    let finish = |shell: &mut Shell, optind: usize, position: usize, value: &str| -> Flow<i32> {
        shell.state.getopts_position = position;
        shell
            .state
            .vars
            .set_scalar("OPTIND", optind.to_string())
            .ok();
        let assigned = assign_reference(shell, &variable, value.to_owned(), false)?;
        Ok(if assigned { 0 } else { 2 })
    };
    let Some(argument) = params.get(optind - 1).cloned() else {
        finish(shell, optind, 0, "?")?;
        return Ok(1);
    };
    let mut position = shell.state.getopts_position;
    if position == 0 {
        if argument == "--" {
            finish(shell, optind + 1, 0, "?")?;
            return Ok(1);
        }
        if !argument.starts_with('-') || argument == "-" {
            finish(shell, optind, 0, "?")?;
            return Ok(1);
        }
        position = 1;
    }
    let chars: Vec<char> = argument.chars().collect();
    let Some(&option) = chars.get(position) else {
        finish(shell, optind, 0, "?")?;
        return Ok(1);
    };
    let next = position + 1;
    let found = if option == ':' {
        None
    } else {
        spec.find(option)
    };
    let Some(found) = found else {
        if silent {
            shell
                .state
                .vars
                .set_scalar("OPTARG", option.to_string())
                .ok();
        } else if !opterr_off {
            shell.err_text(&format!(
                "{}: illegal option -- {option}\n",
                shell.state.arg0
            ));
        }
        let (new_optind, new_position) = if next >= chars.len() {
            (optind + 1, 0)
        } else {
            (optind, next)
        };
        return finish(shell, new_optind, new_position, "?");
    };
    let takes_argument = spec[found + option.len_utf8()..].starts_with(':');
    if !takes_argument {
        let (new_optind, new_position) = if next >= chars.len() {
            (optind + 1, 0)
        } else {
            (optind, next)
        };
        return finish(shell, new_optind, new_position, &option.to_string());
    }
    if next < chars.len() {
        let value: String = chars.get(next..).unwrap_or_default().iter().collect();
        shell.state.vars.set_scalar("OPTARG", value).ok();
        return finish(shell, optind + 1, 0, &option.to_string());
    }
    if let Some(value) = params.get(optind) {
        shell.state.vars.set_scalar("OPTARG", value.clone()).ok();
        optind += 2;
        return finish(shell, optind, 0, &option.to_string());
    }
    if silent {
        shell
            .state
            .vars
            .set_scalar("OPTARG", option.to_string())
            .ok();
        return finish(shell, optind + 1, 0, ":");
    }
    if !opterr_off {
        shell.err_text(&format!(
            "{}: option requires an argument -- {option}\n",
            shell.state.arg0
        ));
    }
    finish(shell, optind + 1, 0, "?")
}

#[cfg(test)]
mod tests {
    use super::{all_fields, split_fields};

    /// Converts the text to the units for the tests.
    fn units(text: &str) -> Vec<(char, bool)> {
        text.chars().map(|c| (c, false)).collect()
    }

    /// Covers the case: splits a line into the variables.
    #[test]
    fn splits_a_line_into_the_variables() {
        assert_eq!(split_fields(&units("a b c"), " \t\n", 3), ["a", "b", "c"]);
        assert_eq!(split_fields(&units("a b c d"), " \t\n", 2), ["a", "b c d"]);
        assert_eq!(split_fields(&units("  a  "), " \t\n", 1), ["a"]);
        assert_eq!(split_fields(&units("a"), " \t\n", 3), ["a"]);
        assert_eq!(split_fields(&units("a:b::c"), ":", 4), ["a", "b", "", "c"]);
        assert_eq!(split_fields(&units("a : b"), " :", 2), ["a", "b"]);
    }

    /// Covers the case: quoted delimiters stay in the field.
    #[test]
    fn quoted_delimiters_stay_in_the_field() {
        let line = vec![
            ('a', false),
            (' ', true),
            ('b', false),
            (' ', false),
            ('c', false),
        ];
        assert_eq!(split_fields(&line, " \t\n", 2), ["a b", "c"]);
    }

    /// Covers the case: splits a whole line for an array.
    #[test]
    fn splits_a_whole_line_for_an_array() {
        assert_eq!(all_fields(&units("a b  c"), " \t\n"), ["a", "b", "c"]);
        assert_eq!(all_fields(&units(""), " \t\n"), Vec::<String>::new());
        assert_eq!(all_fields(&units("x"), " \t\n"), ["x"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
