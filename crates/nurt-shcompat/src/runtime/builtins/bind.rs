// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::bind
// Responsibility:   The builtin `bind`.
// Dependencies:     builtins, readline, shell
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The builtin `bind`: it shows and changes the key maps and the variables of
//! the line editor.

use super::print_usage;
use crate::flow::Flow;
use crate::runtime::completion::names::readline_functions;
use crate::runtime::exec::os_message;
use crate::runtime::readline::inputrc::{self, Context, apply_line, apply_text};
use crate::runtime::readline::keys::translate;
use crate::runtime::readline::{Action, MapId, describe_function};
use crate::runtime::shell::Shell;

/// The options of `bind` that print something.
#[derive(Default)]
struct Flags {
    list: bool,
    functions_readable: bool,
    functions_summary: bool,
    macros_readable: bool,
    macros_summary: bool,
    variables_readable: bool,
    variables_summary: bool,
    commands: bool,
    file: Option<String>,
    query: Option<String>,
    unbind_function: Option<String>,
    remove: Option<String>,
    command: Option<String>,
    map: Option<String>,
}

/// Reads the options; on an error the message is printed and the status is
/// returned.
fn parse(shell: &Shell, name: &str, args: &[String]) -> Result<(Flags, usize), i32> {
    let mut flags = Flags::default();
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
        let mut chars = letters.chars();
        while let Some(letter) = chars.next() {
            match letter {
                'l' => flags.list = true,
                'p' => flags.functions_readable = true,
                'P' => flags.functions_summary = true,
                's' => flags.macros_readable = true,
                'S' => flags.macros_summary = true,
                'v' => flags.variables_readable = true,
                'V' => flags.variables_summary = true,
                'X' => flags.commands = true,
                'f' | 'q' | 'u' | 'r' | 'x' | 'm' => {
                    let rest = chars.as_str();
                    let value = if rest.is_empty() {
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
                    } else {
                        rest.to_owned()
                    };
                    chars = "".chars();
                    match letter {
                        'f' => flags.file = Some(value),
                        'q' => flags.query = Some(value),
                        'u' => flags.unbind_function = Some(value),
                        'r' => flags.remove = Some(value),
                        'x' => flags.command = Some(value),
                        _ => flags.map = Some(value),
                    }
                }
                other => {
                    shell.builtin_error(name, &format!("-{other}: invalid option"));
                    print_usage(shell, name);
                    return Err(2);
                }
            }
        }
        index += 1;
    }
    Ok((flags, index))
}

/// Binds `"keys":command` for `bind -x`; returns the message of a failure.
fn bind_command(shell: &mut Shell, map: MapId, text: &str) -> Result<(), String> {
    let trimmed = text.trim_start();
    let Some(body) = trimmed.strip_prefix('"') else {
        return Err(format!(
            "{text}: first non-whitespace character is not `\"'"
        ));
    };
    let mut escaped = false;
    let mut close = None;
    for (index, c) in body.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            close = Some(index);
            break;
        }
    }
    let Some(close) = close else {
        return Err(format!("no closing `\"' in {text}"));
    };
    let keys = translate(&body[..close]);
    let rest = body[close + 1..].trim_start();
    let Some(command) = rest.strip_prefix(':') else {
        return Err(format!("{trimmed}: missing separator"));
    };
    shell
        .readline
        .bind(map, &keys, Action::Command(command.trim_start().to_owned()));
    Ok(())
}

/// The builtin `bind`.
#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "the function handles the options of `bind` one after another"
)]
/// Runs the bind builtin.
pub(crate) fn bind(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    if !shell.state.options.interactive {
        shell.builtin_error(name, "warning: line editing not enabled");
    }
    crate::runtime::readline::initialize(shell);
    let (flags, first) = match parse(shell, name, args) {
        Ok(parsed) => parsed,
        Err(status) => return Ok(status),
    };
    let mut map = shell.readline.current_map();
    if let Some(requested) = &flags.map {
        match MapId::from_name(requested) {
            Some(id) => map = id,
            None => {
                shell.builtin_error(name, &format!("`{requested}': invalid keymap name"));
                return Ok(1);
            }
        }
    }
    let mut status = 0;
    let mut text = String::new();
    if flags.list {
        for function in readline_functions() {
            text.push_str(function);
            text.push('\n');
        }
    }
    if flags.functions_readable {
        text.push_str(&shell.readline.print_functions(map));
    }
    if flags.functions_summary {
        text.push_str(&shell.readline.print_function_summary(map));
    }
    if flags.macros_readable {
        text.push_str(&shell.readline.print_macros(map));
    }
    if flags.macros_summary {
        text.push_str(&shell.readline.print_macro_summary(map));
    }
    if flags.variables_readable {
        for (variable, value) in shell.readline.variables() {
            text.push_str(&format!("set {variable} {value}\n"));
        }
    }
    if flags.variables_summary {
        for (variable, value) in shell.readline.variables() {
            text.push_str(&format!("{variable} is set to `{value}'\n"));
        }
    }
    if flags.commands {
        text.push_str(&shell.readline.print_commands(map));
    }
    if !text.is_empty() {
        shell.out(&text);
    }
    if let Some(file) = &flags.file {
        match std::fs::read_to_string(file) {
            Ok(contents) => {
                let context = Context {
                    term: shell.state.vars.get_scalar("TERM").unwrap_or_default(),
                };
                let errors = apply_text(
                    &mut shell.readline,
                    &contents,
                    &context,
                    &|path| std::fs::read_to_string(path).ok(),
                    0,
                );
                for (number, message) in errors {
                    shell.err_text(&format!("readline: {file}: line {number}: {message}\n"));
                }
            }
            Err(error) => {
                shell.builtin_error(
                    name,
                    &format!("{file}: cannot read: {}", os_message(&error)),
                );
                status = 1;
            }
        }
    }
    if let Some(function) = &flags.query {
        if inputrc::is_function(function) {
            let sentence =
                describe_function(&shell.readline.map(map), function, "can be invoked via");
            shell.out(&format!("{sentence}\n"));
            if sentence.contains("is not bound") {
                status = 1;
            }
        } else {
            shell.builtin_error(name, &format!("`{function}': unknown function name"));
            status = 1;
        }
    }
    if let Some(function) = &flags.unbind_function {
        if inputrc::is_function(function) {
            shell.readline.unbind_function(map, function);
        } else {
            shell.builtin_error(name, &format!("`{function}': unknown function name"));
            status = 1;
        }
    }
    if let Some(keys) = &flags.remove {
        shell.readline.unbind(map, &translate(keys));
    }
    if let Some(command) = &flags.command
        && let Err(message) = bind_command(shell, map, command)
    {
        shell.builtin_error(name, &message);
        status = 1;
    }
    for argument in args.get(first..).unwrap_or_default() {
        if let Err(message) = apply_line(&mut shell.readline, map, argument) {
            shell.err_text(&format!("readline: {message}\n"));
        }
    }
    Ok(status)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
