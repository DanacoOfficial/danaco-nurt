// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::basic
// Responsibility:   Basic builtins: echo, printf, cd, pwd, exit, return, loops control and arithmetic.
// Dependencies:     expand, printf, shell, sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Basic builtins: `echo`, `printf`, `cd`, `pwd`, `exit`, `return`, the control
//! of loops, `shift`, `times`, the directory stack and `let`.

use std::io;

use super::printf::{decode_backslashes, format};
use super::{assign_reference, invalid_option, is_valid_reference, parse_flags, print_usage};
use crate::dialect::Dialect;
use crate::expand::arithmetic_prefixed;
use crate::flow::{Flow, Interrupt};
use crate::prompt::{format_seconds, now_seconds};
use crate::runtime::exec::os_message;
use crate::runtime::shell::Shell;
use crate::runtime::sys;

/// The builtin `:`.
pub(crate) fn colon(_shell: &mut Shell, _name: &str, _args: &[String]) -> Flow<i32> {
    Ok(0)
}

/// The builtin `true`.
pub(crate) fn true_command(_shell: &mut Shell, _name: &str, _args: &[String]) -> Flow<i32> {
    Ok(0)
}

/// The builtin `false`.
pub(crate) fn false_command(_shell: &mut Shell, _name: &str, _args: &[String]) -> Flow<i32> {
    Ok(1)
}

/// The builtin `echo`.
pub(crate) fn echo(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let bash = shell.state.dialect == Dialect::Bash;
    let mut newline = true;
    let mut escapes = !bash || shell.state.options.shopt("xpg_echo");
    let mut start = 0;
    for argument in args {
        let Some(letters) = argument.strip_prefix('-') else {
            break;
        };
        let known = !letters.is_empty()
            && letters
                .chars()
                .all(|c| c == 'n' || (bash && matches!(c, 'e' | 'E')));
        if !known {
            break;
        }
        for letter in letters.chars() {
            match letter {
                'n' => newline = false,
                'e' => escapes = true,
                _ => escapes = false,
            }
        }
        start += 1;
    }
    let text = args.get(start..).unwrap_or_default().join(" ");
    let mut bytes = if escapes {
        let (decoded, stopped) = decode_backslashes(&text, false);
        if stopped {
            newline = false;
        }
        decoded
    } else {
        text.into_bytes()
    };
    if newline {
        bytes.push(b'\n');
    }
    Ok(shell.out_status(name, &bytes))
}

/// The builtin `printf`.
pub(crate) fn printf_command(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut variable: Option<String> = None;
    let mut rest = args;
    if shell.state.dialect == Dialect::Bash && rest.first().is_some_and(|a| a == "-v") {
        match rest.get(1) {
            Some(target) => {
                variable = Some(target.clone());
                rest = rest.get(2..).unwrap_or_default();
            }
            None => {
                shell.builtin_error(name, "-v: option requires an argument");
                return Ok(2);
            }
        }
    }
    if rest.first().is_some_and(|a| a == "--") {
        rest = rest.get(1..).unwrap_or_default();
    }
    let Some(template) = rest.first() else {
        if shell.state.dialect == Dialect::Bash {
            print_usage(shell, name);
        } else {
            shell.builtin_error(name, "usage: printf format [argument ...]");
        }
        return Ok(2);
    };
    if let Some(target) = &variable
        && !is_valid_reference(target)
    {
        shell.builtin_error(name, &format!("`{target}': not a valid identifier"));
        return Ok(2);
    }
    let time = |pattern: &str, seconds: Option<i64>| {
        format_seconds(pattern, seconds.unwrap_or_else(now_seconds))
    };
    let utf8 = shell.state.locale_is_utf8();
    let formatted = format(template, rest.get(1..).unwrap_or_default(), &time, utf8);
    for message in &formatted.errors {
        shell.builtin_error(name, message);
    }
    match variable {
        Some(target) => {
            let text = String::from_utf8_lossy(&formatted.bytes).into_owned();
            if !assign_reference(shell, &target, text, false)? {
                return Ok(1);
            }
        }
        None => {
            let written = shell.out_status(name, &formatted.bytes);
            if formatted.status == 0 {
                return Ok(written);
            }
        }
    }
    Ok(formatted.status)
}

/// Resolves `.` and `..` in an absolute path without looking at the file system.
pub(crate) fn normalize_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

/// Returns the physical working directory.
fn physical_directory() -> String {
    std::env::current_dir()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Returns the logical working directory.
fn logical_directory(shell: &Shell) -> String {
    match shell.state.vars.get_scalar("PWD") {
        Some(pwd) if pwd.starts_with('/') => pwd,
        _ => physical_directory(),
    }
}

/// Changes the directory and updates `PWD` and `OLDPWD`; returns the new
/// directory.
pub(crate) fn change_directory(
    shell: &mut Shell,
    target: &str,
    physical: bool,
) -> Result<String, io::Error> {
    let old = logical_directory(shell);
    let wanted = if physical {
        target.to_owned()
    } else if target.starts_with('/') {
        normalize_path(target)
    } else {
        normalize_path(&format!("{old}/{target}"))
    };
    std::env::set_current_dir(&wanted)?;
    let new = if physical {
        physical_directory()
    } else {
        wanted
    };
    for (name, value) in [("OLDPWD", old), ("PWD", new.clone())] {
        if shell.state.vars.set_scalar(name, value).is_ok() {
            shell.state.vars.attributes_mut(name).exported = true;
        }
    }
    Ok(new)
}

/// The builtin `pwd`.
pub(crate) fn pwd(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (flags, _) = match parse_flags(args, "LP") {
        Ok(parsed) => parsed,
        Err(letter) => return Ok(invalid_option(shell, name, letter)),
    };
    let physical = flags.last().is_some_and(|f| *f == 'P') || shell.state.options.physical;
    let text = if physical {
        physical_directory()
    } else {
        logical_directory(shell)
    };
    Ok(shell.out_status(name, format!("{text}\n").as_bytes()))
}

/// The builtin `cd`.
pub(crate) fn cd(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    if shell.state.options.restricted {
        shell.builtin_error(name, "restricted");
        return Ok(1);
    }
    let (flags, rest) = match parse_flags(args, "LPe@") {
        Ok(parsed) => parsed,
        Err(letter) => return Ok(invalid_option(shell, name, letter)),
    };
    let physical = flags
        .iter()
        .rev()
        .find(|f| matches!(f, 'L' | 'P'))
        .map_or(shell.state.options.physical, |f| *f == 'P');
    if rest.len() > 1 {
        shell.builtin_error(name, "too many arguments");
        return Ok(if shell.state.dialect == Dialect::Bash {
            2
        } else {
            1
        });
    }
    if shell.state.dialect == Dialect::Bash && rest.first().is_some_and(String::is_empty) {
        shell.builtin_error(name, "null directory");
        return Ok(1);
    }
    let mut announce = false;
    let target = match rest.first().map(String::as_str) {
        None => match shell.state.vars.get_scalar("HOME") {
            Some(home) if !home.is_empty() => home,
            _ => {
                shell.builtin_error(name, "HOME not set");
                return Ok(1);
            }
        },
        Some("-") => match shell.state.vars.get_scalar("OLDPWD") {
            Some(old) if !old.is_empty() => {
                announce = true;
                old
            }
            _ => {
                shell.builtin_error(name, "OLDPWD not set");
                return Ok(1);
            }
        },
        Some(directory) => directory.to_owned(),
    };
    let relative = !target.starts_with('/')
        && !target.starts_with("./")
        && !target.starts_with("../")
        && target != "."
        && target != "..";
    let mut candidates = vec![(target.clone(), false)];
    if relative && let Some(cdpath) = shell.state.vars.get_scalar("CDPATH") {
        candidates.clear();
        for entry in cdpath.split(':') {
            if entry.is_empty() || entry == "." {
                candidates.push((target.clone(), false));
            } else {
                candidates.push((format!("{}/{target}", entry.trim_end_matches('/')), true));
            }
        }
        candidates.push((target.clone(), false));
    }
    let mut last_error = None;
    for (candidate, from_path) in candidates {
        match change_directory(shell, &candidate, physical) {
            Ok(new) => {
                if announce || from_path {
                    shell.out(&format!("{new}\n"));
                }
                return Ok(0);
            }
            Err(error) => last_error = Some(error),
        }
    }
    let message = last_error.map_or_else(String::new, |error| os_message(&error));
    shell.builtin_error(name, &format!("{target}: {message}"));
    Ok(if shell.state.dialect == Dialect::Bash {
        1
    } else {
        2
    })
}

/// Parses the exit status from the text.
fn parse_status(text: &str) -> Option<i32> {
    text.trim().parse::<i64>().ok().map(|n| (n & 0xff) as i32)
}

/// The builtins `exit` and `logout`.
pub(crate) fn exit(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    // The builtin `exit` of an interactive bash says that it leaves, except in a
    // subshell; `logout` says nothing.
    if name == "exit"
        && shell.state.options.interactive
        && shell.subshell_level == 0
        && shell.state.dialect == crate::dialect::Dialect::Bash
    {
        shell.err_text(if shell.state.options.login {
            "logout\n"
        } else {
            "exit\n"
        });
    }
    if shell.state.options.login
        && shell.subshell_level == 0
        && shell.state.dialect == crate::dialect::Dialect::Bash
    {
        shell.run_logout = true;
    }
    let status = match args.first() {
        None => shell.state.status,
        Some(argument) => match parse_status(argument) {
            Some(status) => {
                if args.len() > 1 {
                    shell.builtin_error(name, "too many arguments");
                    return Ok(2);
                }
                status
            }
            None => {
                shell.builtin_error(name, &format!("{argument}: numeric argument required"));
                2
            }
        },
    };
    Err(Interrupt::Exit(status))
}

/// The builtin `return`.
pub(crate) fn return_command(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    if shell.frames.is_empty() && shell.source_names.len() <= 1 {
        shell.builtin_error(name, "can only `return' from a function or sourced script");
        return Ok(2);
    }
    if args.len() > 1 {
        shell.builtin_error(name, "too many arguments");
        return Ok(2);
    }
    let status = match args.first() {
        None => shell.state.status,
        Some(argument) => match parse_status(argument) {
            Some(status) => status,
            None => {
                shell.builtin_error(name, &format!("{argument}: numeric argument required"));
                2
            }
        },
    };
    Err(Interrupt::Return(status))
}

/// Reads the count of `break` and `continue`. The inner result is the status
/// when the builtin does not leave a loop; a count that is no number ends the
/// shell, as it does in bash.
fn loop_count(shell: &mut Shell, name: &str, args: &[String]) -> Flow<Result<u32, i32>> {
    if shell.loop_depth == 0 {
        shell.builtin_error(name, "only meaningful in a `for', `while', or `until' loop");
        return Ok(Err(0));
    }
    let count = match args.first() {
        None => 1,
        Some(argument) => match argument.trim().parse::<i64>() {
            Ok(number) if number >= 1 => u32::try_from(number).unwrap_or(u32::MAX),
            Ok(_) => {
                shell.builtin_error(name, &format!("{argument}: loop count out of range"));
                return Ok(Err(1));
            }
            Err(_) => {
                shell.builtin_error(name, &format!("{argument}: numeric argument required"));
                return Err(Interrupt::Exit(2));
            }
        },
    };
    if args.len() > 1 {
        shell.builtin_error(name, "too many arguments");
        return Ok(Err(2));
    }
    Ok(Ok(count.min(shell.loop_depth)))
}

/// The builtin `break`.
pub(crate) fn break_command(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    match loop_count(shell, name, args)? {
        Ok(count) => Err(Interrupt::Break(count)),
        // A count out of range ends all the loops, with the status 1.
        Err(1) if shell.loop_depth > 0 && shell.state.dialect == Dialect::Bash => {
            shell.state.status = 1;
            Err(Interrupt::Break(shell.loop_depth))
        }
        Err(status) => Ok(status),
    }
}

/// The builtin `continue`.
pub(crate) fn continue_command(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    match loop_count(shell, name, args)? {
        Ok(count) => Err(Interrupt::Continue(count)),
        Err(1) if shell.loop_depth > 0 && shell.state.dialect == Dialect::Bash => {
            shell.state.status = 1;
            Err(Interrupt::Continue(shell.loop_depth))
        }
        Err(status) => Ok(status),
    }
}

/// The builtin `shift`.
pub(crate) fn shift(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let bash = shell.state.dialect == Dialect::Bash;
    let count = match args.first() {
        None => 1,
        Some(argument) => match argument.trim().parse::<i64>() {
            Ok(number) => number,
            Err(_) => {
                shell.builtin_error(name, &format!("{argument}: numeric argument required"));
                return Ok(if bash { 2 } else { 1 });
            }
        },
    };
    if args.len() > 1 {
        shell.builtin_error(name, "too many arguments");
        return Ok(if bash { 2 } else { 1 });
    }
    let Ok(count) = usize::try_from(count) else {
        shell.builtin_error(name, &format!("{count}: shift count out of range"));
        return Ok(1);
    };
    if count > shell.state.positional.len() {
        if !bash || shell.state.options.shopt("shift_verbose") {
            shell.builtin_error(name, &format!("{count}: shift count out of range"));
        }
        if !bash && !shell.state.options.interactive {
            // A POSIX shell ends after an error of a special builtin.
            return Err(Interrupt::Exit(2));
        }
        return Ok(1);
    }
    shell.state.positional.drain(..count);
    Ok(0)
}

/// Formats the seconds as the clock text of the times builtin.
fn clock(seconds: f64) -> String {
    let minutes = (seconds / 60.0).floor();
    format!("{minutes:.0}m{:.3}s", seconds - minutes * 60.0)
}

/// The builtin `times`.
pub(crate) fn times(shell: &mut Shell, _name: &str, _args: &[String]) -> Flow<i32> {
    let (user, system) = sys::self_times();
    let (child_user, child_system) = sys::children_times();
    shell.out(&format!(
        "{} {}\n{} {}\n",
        clock(user),
        clock(system),
        clock(child_user),
        clock(child_system)
    ));
    Ok(0)
}

/// The builtin `let`.
pub(crate) fn let_command(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    if args.is_empty() {
        shell.builtin_error(name, "expression expected");
        return Ok(1);
    }
    let mut value = 0;
    let prefix = format!("{name}: ");
    for argument in args {
        match arithmetic_prefixed(shell, argument, &prefix) {
            Ok(result) => value = result,
            Err(Interrupt::Discard(_)) => return Ok(1),
            Err(other) => return Err(other),
        }
    }
    Ok(i32::from(value == 0))
}

/// Abbreviates the path with the tilde.
fn abbreviate(shell: &Shell, path: &str, long: bool) -> String {
    if long {
        return path.to_owned();
    }
    match shell.state.vars.get_scalar("HOME") {
        Some(home) if !home.is_empty() && path == home => "~".to_owned(),
        Some(home) if !home.is_empty() && path.starts_with(&format!("{home}/")) => {
            format!("~{}", &path[home.len()..])
        }
        _ => path.to_owned(),
    }
}

/// Returns the entries of the directory stack.
fn stack_entries(shell: &Shell) -> Vec<String> {
    let mut entries = vec![logical_directory(shell)];
    entries.extend(shell.dir_stack.iter().cloned());
    entries
}

/// Prints the directory stack.
fn print_stack(shell: &Shell, long: bool, per_line: bool, numbered: bool) {
    let entries = stack_entries(shell);
    if numbered {
        for (index, entry) in entries.iter().enumerate() {
            shell.out(&format!("{index:2}  {}\n", abbreviate(shell, entry, long)));
        }
    } else if per_line {
        for entry in &entries {
            shell.out(&format!("{}\n", abbreviate(shell, entry, long)));
        }
    } else {
        let line: Vec<String> = entries
            .iter()
            .map(|entry| abbreviate(shell, entry, long))
            .collect();
        shell.out(&format!("{}\n", line.join(" ")));
    }
}

/// The builtin `dirs`.
pub(crate) fn dirs(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (flags, _) = match parse_flags(args, "clpv") {
        Ok(parsed) => parsed,
        Err(letter) => return Ok(invalid_option(shell, name, letter)),
    };
    if flags.contains(&'c') {
        shell.dir_stack.clear();
        return Ok(0);
    }
    print_stack(
        shell,
        flags.contains(&'l'),
        flags.contains(&'p'),
        flags.contains(&'v'),
    );
    Ok(0)
}

/// Parses the index of the directory stack.
fn stack_index(argument: &str, size: usize) -> Option<usize> {
    let number = argument
        .strip_prefix('+')
        .or_else(|| argument.strip_prefix('-'))?;
    let index: usize = number.parse().ok()?;
    if index >= size {
        return None;
    }
    Some(if argument.starts_with('-') {
        size - 1 - index
    } else {
        index
    })
}

/// The builtin `pushd`.
pub(crate) fn pushd(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (flags, rest) = match parse_flags(args, "n") {
        Ok(parsed) => parsed,
        Err(letter) => {
            if rest_is_stack_index(args) {
                (Vec::new(), args)
            } else {
                return Ok(invalid_option(shell, name, letter));
            }
        }
    };
    let quiet = flags.contains(&'n');
    let current = logical_directory(shell);
    match rest.first().map(String::as_str) {
        None => {
            if shell.dir_stack.is_empty() {
                shell.builtin_error(name, "no other directory");
                return Ok(1);
            }
            let top = shell.dir_stack.remove(0);
            if let Err(error) = change_directory(shell, &top, false) {
                shell.builtin_error(name, &format!("{top}: {}", os_message(&error)));
                shell.dir_stack.insert(0, top);
                return Ok(1);
            }
            shell.dir_stack.insert(0, current);
        }
        Some(argument) if argument.starts_with('+') || argument.starts_with('-') => {
            let entries = stack_entries(shell);
            let Some(index) = stack_index(argument, entries.len()) else {
                shell.builtin_error(
                    name,
                    &format!("{argument}: directory stack index out of range"),
                );
                return Ok(1);
            };
            let mut rotated = entries;
            rotated.rotate_left(index);
            let target = rotated.remove(0);
            if let Err(error) = change_directory(shell, &target, false) {
                shell.builtin_error(name, &format!("{target}: {}", os_message(&error)));
                return Ok(1);
            }
            shell.dir_stack = rotated;
        }
        Some(directory) => {
            if quiet {
                shell.dir_stack.insert(0, directory.to_owned());
            } else {
                if let Err(error) = change_directory(shell, directory, false) {
                    shell.builtin_error(name, &format!("{directory}: {}", os_message(&error)));
                    return Ok(1);
                }
                shell.dir_stack.insert(0, current);
            }
        }
    }
    print_stack(shell, false, false, false);
    Ok(0)
}

/// Returns whether the arguments start with an index of the stack.
fn rest_is_stack_index(args: &[String]) -> bool {
    args.first().is_some_and(|a| {
        (a.starts_with('+') || a.starts_with('-'))
            && a[1..].chars().all(|c| c.is_ascii_digit())
            && a.len() > 1
    })
}

/// The builtin `popd`.
pub(crate) fn popd(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (flags, rest) = match parse_flags(args, "n") {
        Ok(parsed) => parsed,
        Err(letter) => {
            if rest_is_stack_index(args) {
                (Vec::new(), args)
            } else {
                return Ok(invalid_option(shell, name, letter));
            }
        }
    };
    if shell.dir_stack.is_empty() {
        shell.builtin_error(name, "directory stack empty");
        return Ok(1);
    }
    let quiet = flags.contains(&'n');
    match rest.first() {
        None => {
            let top = shell.dir_stack.remove(0);
            if !quiet && let Err(error) = change_directory(shell, &top, false) {
                shell.builtin_error(name, &format!("{top}: {}", os_message(&error)));
                shell.dir_stack.insert(0, top);
                return Ok(1);
            }
        }
        Some(argument) => {
            let entries = stack_entries(shell);
            let Some(index) = stack_index(argument, entries.len()) else {
                shell.builtin_error(
                    name,
                    &format!("{argument}: directory stack index out of range"),
                );
                return Ok(1);
            };
            if index == 0 {
                let top = shell.dir_stack.remove(0);
                if let Err(error) = change_directory(shell, &top, false) {
                    shell.builtin_error(name, &format!("{top}: {}", os_message(&error)));
                    return Ok(1);
                }
            } else {
                shell.dir_stack.remove(index - 1);
            }
        }
    }
    print_stack(shell, false, false, false);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::{normalize_path, stack_index};

    /// Covers the case: normalizes paths lexically.
    #[test]
    fn normalizes_paths_lexically() {
        assert_eq!(normalize_path("/a/b/../c/./d"), "/a/c/d");
        assert_eq!(normalize_path("/../.."), "/");
        assert_eq!(normalize_path("/a//b/"), "/a/b");
        assert_eq!(normalize_path("/"), "/");
    }

    /// Covers the case: resolves stack indexes from both ends.
    #[test]
    fn resolves_stack_indexes_from_both_ends() {
        assert_eq!(stack_index("+0", 3), Some(0));
        assert_eq!(stack_index("+2", 3), Some(2));
        assert_eq!(stack_index("-0", 3), Some(2));
        assert_eq!(stack_index("-2", 3), Some(0));
        assert_eq!(stack_index("+3", 3), None);
        assert_eq!(stack_index("x", 3), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
