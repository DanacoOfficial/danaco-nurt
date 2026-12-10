// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::complete
// Responsibility:   The builtins `compgen`, `complete` and `compopt`.
// Dependencies:     builtins, completion, shell
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The builtins `compgen`, `complete` and `compopt`.

use std::collections::BTreeMap;

use super::print_usage;
use crate::flow::Flow;
use crate::runtime::completion::generate::{Invocation, generate};
use crate::runtime::completion::spec::{
    CompSpec, DEFAULT_KEY, EMPTY_KEY, INITIAL_KEY, action_bit, option_bit, short_action_bit,
};
use crate::runtime::shell::Shell;
use crate::vars::Value;

/// The result of reading the options of `complete` or `compgen`.
struct Parsed {
    spec: CompSpec,
    print: bool,
    remove: bool,
    default: bool,
    empty: bool,
    initial: bool,
    any_option: bool,
    variable: Option<String>,
    rest: usize,
}

/// Reads the options of `complete` and `compgen`. On an error the message is
/// printed and the status is returned.
fn parse_options(shell: &Shell, name: &str, args: &[String]) -> Result<Parsed, i32> {
    let complete = name == "complete";
    let mut parsed = Parsed {
        spec: CompSpec::default(),
        print: false,
        remove: false,
        default: false,
        empty: false,
        initial: false,
        any_option: false,
        variable: None,
        rest: 0,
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
        parsed.any_option = true;
        let chars: Vec<char> = letters.chars().collect();
        let mut position = 0;
        while let Some(&letter) = chars.get(position) {
            position += 1;
            if "oAGWPSXFC".contains(letter) || (letter == 'V' && !complete) {
                let value = if position < chars.len() {
                    let rest: String = chars.get(position..).unwrap_or_default().iter().collect();
                    position = chars.len();
                    rest
                } else {
                    index += 1;
                    match args.get(index) {
                        Some(value) => value.clone(),
                        None => {
                            shell.builtin_error(
                                name,
                                &format!("-{letter}: option requires an argument"),
                            );
                            print_usage(shell, name);
                            return Err(2);
                        }
                    }
                };
                if letter == 'V' {
                    parsed.variable = Some(value);
                } else {
                    apply_value(shell, name, &mut parsed.spec, letter, value)?;
                }
            } else if let Some(bit) = short_action_bit(letter) {
                parsed.spec.actions |= bit;
            } else {
                match letter {
                    'p' if complete => parsed.print = true,
                    'r' if complete => parsed.remove = true,
                    'D' if complete => parsed.default = true,
                    'E' if complete => parsed.empty = true,
                    'I' if complete => parsed.initial = true,
                    _ => {
                        shell.builtin_error(name, &format!("-{letter}: invalid option"));
                        print_usage(shell, name);
                        return Err(2);
                    }
                }
            }
        }
        index += 1;
    }
    parsed.rest = index;
    Ok(parsed)
}

/// Stores the value of one option that takes an argument.
fn apply_value(
    shell: &Shell,
    name: &str,
    spec: &mut CompSpec,
    letter: char,
    value: String,
) -> Result<(), i32> {
    match letter {
        'o' => match option_bit(&value) {
            Some(bit) => spec.options |= bit,
            None => {
                shell.builtin_error(name, &format!("{value}: invalid option name"));
                return Err(2);
            }
        },
        'A' => match action_bit(&value) {
            Some(bit) => spec.actions |= bit,
            None => {
                shell.builtin_error(name, &format!("{value}: invalid action name"));
                return Err(2);
            }
        },
        'F' => {
            if value.chars().any(char::is_whitespace) {
                shell.builtin_error(name, &format!("`{value}': not a valid identifier"));
                return Err(2);
            }
            if name == "compgen" {
                shell.builtin_error(name, "warning: -F option may not work as you expect");
            }
            spec.function = Some(value);
        }
        'C' => {
            if name == "compgen" {
                shell.builtin_error(name, "warning: -C option may not work as you expect");
            }
            spec.command = Some(value);
        }
        'G' => spec.glob = Some(value),
        'W' => spec.words = Some(value),
        'P' => spec.prefix = Some(value),
        'S' => spec.suffix = Some(value),
        'X' => spec.filter = Some(value),
        _ => {}
    }
    Ok(())
}

/// The builtin `compgen`.
pub(crate) fn compgen(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let parsed = match parse_options(shell, name, args) {
        Ok(parsed) => parsed,
        Err(status) => return Ok(status),
    };
    let spec = &parsed.spec;
    if parsed.variable.is_none()
        && spec.actions == 0
        && spec.options == 0
        && spec.glob.is_none()
        && spec.words.is_none()
        && spec.function.is_none()
        && spec.command.is_none()
        && spec.prefix.is_none()
        && spec.suffix.is_none()
        && spec.filter.is_none()
    {
        return Ok(0);
    }
    if let Some(variable) = &parsed.variable
        && !crate::vars::is_valid_name(variable)
    {
        shell.builtin_error(name, &format!("`{variable}': not a valid identifier"));
        return Ok(2);
    }
    let word = args.get(parsed.rest).cloned().unwrap_or_default();
    let call = Invocation {
        command: "compgen",
        word: &word,
        previous: "",
    };
    let generated = generate(shell, &parsed.spec, &call)?;
    if let Some(variable) = &parsed.variable {
        return Ok(store_words(shell, name, variable, &generated.words));
    }
    if generated.words.is_empty() {
        return Ok(1);
    }
    let mut text = String::new();
    for candidate in &generated.words {
        text.push_str(candidate);
        text.push('\n');
    }
    Ok(shell.out_status(name, text.as_bytes()))
}

/// Stores the words in the indexed array `variable` for `compgen -V`.
fn store_words(shell: &mut Shell, name: &str, variable: &str, words: &[String]) -> i32 {
    if let Some(existing) = shell.state.vars.get(variable) {
        if existing.readonly {
            shell.error(&format!("{variable}: readonly variable"));
            return 1;
        }
        if matches!(existing.value, Some(Value::Assoc(_))) {
            shell.builtin_error(name, &format!("{variable}: not an indexed array"));
            return 1;
        }
    }
    let map: BTreeMap<i64, String> = words
        .iter()
        .enumerate()
        .map(|(index, word)| (i64::try_from(index).unwrap_or(0), word.clone()))
        .collect();
    shell
        .state
        .vars
        .set_value(variable, Value::Indexed(map))
        .ok();
    i32::from(words.is_empty())
}

/// Returns the key of the special specification that the options select.
fn special_key(parsed: &Parsed) -> Option<&'static str> {
    if parsed.default {
        Some(DEFAULT_KEY)
    } else if parsed.empty {
        Some(EMPTY_KEY)
    } else if parsed.initial {
        Some(INITIAL_KEY)
    } else {
        None
    }
}

/// Prints the specifications of `names`, or all of them in the order of the
/// table when `names` is empty.
fn print_specs(shell: &mut Shell, name: &str, names: &[String]) -> i32 {
    let keys: Vec<String> = if names.is_empty() {
        shell.completions.ordered_keys()
    } else {
        names.to_vec()
    };
    let mut status = 0;
    for key in keys {
        match shell.completions.get(&key) {
            Some(spec) => shell.out(&spec.print(&key)),
            None => {
                shell.builtin_error(name, &format!("{key}: no completion specification"));
                status = 1;
            }
        }
    }
    status
}

/// The builtin `complete`.
pub(crate) fn complete(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let parsed = match parse_options(shell, name, args) {
        Ok(parsed) => parsed,
        Err(status) => return Ok(status),
    };
    let names: Vec<String> = args.get(parsed.rest..).unwrap_or_default().to_vec();
    let special = special_key(&parsed);
    if parsed.print || !parsed.any_option && names.is_empty() {
        let selected: Vec<String> = special.map_or(names, |key| vec![key.to_owned()]);
        return Ok(print_specs(shell, name, &selected));
    }
    if parsed.remove {
        if let Some(key) = special {
            if shell.completions.remove(key) {
                return Ok(0);
            }
            shell.builtin_error(name, &format!("{key}: no completion specification"));
            return Ok(1);
        }
        if names.is_empty() {
            shell.completions.clear();
            return Ok(0);
        }
        let mut status = 0;
        for key in &names {
            if !shell.completions.remove(key) {
                shell.builtin_error(name, &format!("{key}: no completion specification"));
                status = 1;
            }
        }
        return Ok(status);
    }
    if let Some(key) = special {
        shell.completions.insert(key, parsed.spec);
        return Ok(0);
    }
    if names.is_empty() {
        print_usage(shell, name);
        return Ok(2);
    }
    for key in &names {
        shell.completions.insert(key, parsed.spec.clone());
    }
    Ok(0)
}

/// The builtin `compopt`.
pub(crate) fn compopt(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut set = 0u32;
    let mut clear = 0u32;
    let (mut default, mut empty, mut initial) = (false, false, false);
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        if argument == "--" {
            index += 1;
            break;
        }
        let enable = argument.starts_with('-');
        if !(enable || argument.starts_with('+')) || argument.len() < 2 {
            break;
        }
        let mut chars = argument[1..].chars();
        while let Some(letter) = chars.next() {
            match letter {
                'o' => {
                    let value = if chars.as_str().is_empty() {
                        index += 1;
                        match args.get(index) {
                            Some(value) => value.clone(),
                            None => {
                                shell.builtin_error(name, "-o: option requires an argument");
                                print_usage(shell, name);
                                return Ok(2);
                            }
                        }
                    } else {
                        let rest = chars.as_str().to_owned();
                        chars = "".chars();
                        rest
                    };
                    let Some(bit) = option_bit(&value) else {
                        shell.builtin_error(name, &format!("{value}: invalid option name"));
                        return Ok(2);
                    };
                    if enable {
                        set |= bit;
                        clear &= !bit;
                    } else {
                        clear |= bit;
                        set &= !bit;
                    }
                }
                'D' => default = true,
                'E' => empty = true,
                'I' => initial = true,
                other => {
                    shell
                        .builtin_error(name, &format!("{}{other}: invalid option", &argument[..1]));
                    print_usage(shell, name);
                    return Ok(2);
                }
            }
        }
        index += 1;
    }
    let names = args.get(index..).unwrap_or_default();
    let special = if default {
        Some(DEFAULT_KEY)
    } else if empty {
        Some(EMPTY_KEY)
    } else if initial {
        Some(INITIAL_KEY)
    } else {
        None
    };
    if special.is_none() && names.is_empty() {
        return Ok(match shell.completion_options {
            Some(options) => {
                shell.completion_options = Some((options | set) & !clear);
                0
            }
            None => {
                shell.builtin_error(name, "not currently executing completion function");
                1
            }
        });
    }
    let keys: Vec<String> = match special {
        Some(key) => vec![key.to_owned()],
        None => names.to_vec(),
    };
    let mut status = 0;
    for key in keys {
        match shell.completions.get_mut(&key) {
            Some(spec) => spec.options = (spec.options | set) & !clear,
            None => {
                shell.builtin_error(name, &format!("{key}: no completion specification"));
                status = 1;
            }
        }
    }
    Ok(status)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
