// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::history
// Responsibility:   The builtins `history` and `fc`.
// Dependencies:     builtins, history, shell
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The builtins `history` and `fc`.

use super::print_usage;
use crate::flow::Flow;
use crate::prompt::{format_seconds, now_seconds};
use crate::runtime::history::expand::{Characters, Outcome, expand};
use crate::runtime::history::{self as hist, size_limit};
use crate::runtime::shell::Shell;

/// Parses the number of an offset; returns `None` for text that is not a number.
fn parse_number(text: &str) -> Option<i64> {
    text.trim().parse::<i64>().ok()
}

/// The builtin `history`.
#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "the function handles the options of `history` one after another"
)]
/// Runs the history builtin.
pub(crate) fn history(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut clear = false;
    let mut delete: Option<String> = None;
    let (mut append, mut read_new, mut read, mut write) = (false, false, false, false);
    let (mut print, mut store) = (false, false);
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
                'c' => clear = true,
                'a' => append = true,
                'n' => read_new = true,
                'r' => read = true,
                'w' => write = true,
                'p' => print = true,
                's' => store = true,
                'd' => {
                    let rest = chars.as_str();
                    let value = if rest.is_empty() {
                        index += 1;
                        match args.get(index) {
                            Some(value) => value.clone(),
                            None => {
                                shell.builtin_error(name, "-d: option requires an argument");
                                print_usage(shell, name);
                                return Ok(2);
                            }
                        }
                    } else {
                        rest.to_owned()
                    };
                    chars = "".chars();
                    delete = Some(value);
                }
                other => {
                    shell.builtin_error(name, &format!("-{other}: invalid option"));
                    print_usage(shell, name);
                    return Ok(2);
                }
            }
        }
        index += 1;
    }
    let rest = args.get(index..).unwrap_or_default();
    let file_flags = [append, read_new, read, write];
    if file_flags.iter().filter(|flag| **flag).count() > 1 {
        shell.builtin_error(name, "cannot use more than one of -anrw");
        return Ok(1);
    }
    if clear {
        shell.history.clear();
        if !(delete.is_some() || append || read_new || read || write || print || store) {
            return Ok(0);
        }
    }
    if let Some(offset) = delete {
        return Ok(delete_entry(shell, name, &offset));
    }
    if append || read_new || read || write {
        let path = rest.first().cloned().or_else(|| hist::file_path(shell));
        let Some(path) = path else {
            shell.builtin_error(name, "no history file");
            return Ok(1);
        };
        let stamps = hist::stamps_enabled(shell);
        let limit = size_limit(shell);
        let result = if append {
            shell.history.append_file(&path, stamps)
        } else if write {
            shell.history.write_file(&path, stamps)
        } else {
            shell.history.read_file(&path, read_new, limit).map(|_| ())
        };
        // A file that cannot be read or written is not reported, as in bash.
        return Ok(i32::from(result.is_err()));
    }
    if print || store {
        // The line of this command is the newest entry: it is dropped, so that
        // `!!` means the command before it and `-s` stores in its place.
        if shell.state.options.interactive && !rest.is_empty() {
            let last = shell.history.entries.len().saturating_sub(1);
            shell.history.remove(last);
        }
    }
    if print {
        let characters = Characters::default();
        let texts = shell.history.texts();
        for argument in rest {
            match expand(argument, &texts, shell.history.base, characters) {
                Outcome::Unchanged => shell.out(&format!("{argument}\n")),
                Outcome::Changed(text) | Outcome::Print(text) => shell.out(&format!("{text}\n")),
                Outcome::Error(_) => {
                    shell.builtin_error(name, &format!("{argument}: history expansion failed"));
                    return Ok(1);
                }
            }
        }
        return Ok(0);
    }
    if store {
        let line = rest.join(" ");
        if !line.is_empty() || !rest.is_empty() {
            let limit = size_limit(shell);
            shell.history.push(line, Some(now_seconds()), limit);
        }
        return Ok(0);
    }
    list(shell, name, rest)
}

/// Deletes the entry or the range of entries that `history -d` names.
fn delete_entry(shell: &mut Shell, name: &str, offset: &str) -> i32 {
    let length = i64::try_from(shell.history.entries.len()).unwrap_or(0);
    let base = i64::try_from(shell.history.base).unwrap_or(1);
    // A negative number counts back from the end of the list.
    let resolve = |number: i64| {
        if number < 0 {
            base + length + number
        } else {
            number
        }
    };
    let valid = |position: i64| position >= base && position < base + length;
    let range = offset
        .char_indices()
        .skip(1)
        .find(|(_, c)| *c == '-')
        .map(|(index, _)| (&offset[..index], &offset[index + 1..]));
    let (first, last) = match range {
        Some((from, to)) => {
            let (Some(from_number), Some(to_number)) = (parse_number(from), parse_number(to))
            else {
                shell.builtin_error(name, &format!("{offset}: history position out of range"));
                return 1;
            };
            let (first, last) = (resolve(from_number), resolve(to_number));
            if !valid(first) {
                shell.builtin_error(name, &format!("{from}: history position out of range"));
                return 1;
            }
            if !valid(last) {
                shell.builtin_error(name, &format!("{to}: history position out of range"));
                return 1;
            }
            (first, last)
        }
        None => {
            let Some(number) = parse_number(offset) else {
                shell.builtin_error(name, &format!("{offset}: invalid number"));
                return 1;
            };
            let position = resolve(number);
            if !valid(position) {
                shell.builtin_error(name, &format!("{offset}: history position out of range"));
                return 1;
            }
            (position, position)
        }
    };
    if first > last {
        // Bash deletes nothing and fails without a message when the range runs backwards.
        return 1;
    }
    for number in (first..=last).rev() {
        let index = usize::try_from(number - base).unwrap_or(0);
        shell.history.remove(index);
    }
    0
}

/// Lists the entries, all of them or the last `count`.
fn list(shell: &mut Shell, name: &str, rest: &[String]) -> Flow<i32> {
    let total = shell.history.entries.len();
    let mut start = 0;
    if let Some(argument) = rest.first() {
        match parse_number(argument) {
            Some(count) if count >= 0 => {
                start = total.saturating_sub(usize::try_from(count).unwrap_or(usize::MAX));
            }
            Some(_) => {
                shell.builtin_error(name, &format!("{argument}: invalid option"));
                print_usage(shell, name);
                return Ok(2);
            }
            None => {
                shell.builtin_error(name, &format!("{argument}: numeric argument required"));
                return Ok(2);
            }
        }
        if rest.len() > 1 {
            shell.builtin_error(name, "too many arguments");
            return Ok(2);
        }
    }
    let format = shell.state.vars.get_scalar("HISTTIMEFORMAT");
    let mut text = String::new();
    for (offset, entry) in shell.history.entries.iter().enumerate().skip(start) {
        let number = shell.history.base + offset;
        let stamp = match (&format, entry.time) {
            (Some(format), Some(time)) => format_seconds(format, time),
            (Some(format), None) => format_seconds(format, 0),
            _ => String::new(),
        };
        text.push_str(&format!("{number:5}  {stamp}{}\n", entry.text));
    }
    Ok(shell.out_status(name, text.as_bytes()))
}

/// The builtin `fc`.
#[allow(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "the function handles the forms of `fc` one after another"
)]
/// Runs the fc builtin.
pub(crate) fn fc(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut editor: Option<String> = None;
    let (mut list, mut numbers, mut reverse, mut substitute) = (false, true, false, false);
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        if argument == "--" {
            index += 1;
            break;
        }
        let Some(letters) = argument.strip_prefix('-') else {
            break;
        };
        if letters.is_empty() || letters.chars().all(|c| c.is_ascii_digit()) {
            break;
        }
        let mut chars = letters.chars();
        while let Some(letter) = chars.next() {
            match letter {
                'l' => list = true,
                'n' => numbers = false,
                'r' => reverse = true,
                's' => substitute = true,
                'e' => {
                    let rest = chars.as_str();
                    let value = if rest.is_empty() {
                        index += 1;
                        match args.get(index) {
                            Some(value) => value.clone(),
                            None => {
                                shell.builtin_error(name, "-e: option requires an argument");
                                print_usage(shell, name);
                                return Ok(2);
                            }
                        }
                    } else {
                        rest.to_owned()
                    };
                    chars = "".chars();
                    editor = Some(value);
                }
                other => {
                    shell.builtin_error(name, &format!("-{other}: invalid option"));
                    print_usage(shell, name);
                    return Ok(2);
                }
            }
        }
        index += 1;
    }
    let rest = args.get(index..).unwrap_or_default();
    // The `fc` command is the newest entry while it runs; it is not part of the range.
    let mut entries = shell.history.texts();
    if shell.state.options.interactive && !entries.is_empty() {
        entries.pop();
    }
    let base = shell.history.base;
    if substitute {
        return fc_substitute(shell, name, rest, &entries);
    }
    let total = i64::try_from(entries.len()).unwrap_or(0);
    let resolve = |text: &str| -> Result<i64, String> {
        if let Some(number) = parse_number(text) {
            let absolute = if number < 0 {
                i64::try_from(base).unwrap_or(1) + total + number
            } else {
                number
            };
            return Ok(absolute);
        }
        entries
            .iter()
            .rposition(|entry| entry.starts_with(text))
            .map(|position| i64::try_from(base + position).unwrap_or(0))
            .ok_or_else(|| "no command found".to_owned())
    };
    let default_last = i64::try_from(base).unwrap_or(1) + total - 1;
    let first_text = rest.first();
    let last_text = rest.get(1);
    let (first, last) = if list {
        let first = match first_text {
            Some(text) => resolve(text),
            None => Ok((default_last - 15).max(i64::try_from(base).unwrap_or(1))),
        };
        let last = match last_text {
            Some(text) => resolve(text),
            None => Ok(default_last),
        };
        match (first, last) {
            (Ok(first), Ok(last)) => (first, last),
            (Err(message), _) | (_, Err(message)) => {
                shell.builtin_error(name, &message);
                return Ok(1);
            }
        }
    } else {
        let first = match first_text {
            Some(text) => resolve(text),
            None => Ok(default_last),
        };
        match first {
            Ok(first) => (
                first,
                last_text
                    .map_or(Ok(first), |text| resolve(text))
                    .unwrap_or(first),
            ),
            Err(message) => {
                shell.builtin_error(name, &message);
                return Ok(1);
            }
        }
    };
    let low = i64::try_from(base).unwrap_or(1);
    let high = low + total - 1;
    let clamp = |number: i64| number.clamp(low, high);
    if total == 0 {
        shell.builtin_error(name, "no command found");
        return Ok(1);
    }
    // A first line beyond the newest entry lists from the oldest one.
    let first = if list && first > high { low } else { first };
    let (first, last) = (clamp(first), clamp(last));
    let backwards = first > last;
    let (from, to) = if backwards {
        (last, first)
    } else {
        (first, last)
    };
    let mut lines: Vec<(i64, String)> = (from..=to)
        .map(|number| {
            let position = usize::try_from(number - low).unwrap_or(0);
            (number, entries.get(position).cloned().unwrap_or_default())
        })
        .collect();
    if backwards != reverse {
        lines.reverse();
    }
    if list {
        let mut text = String::new();
        for (number, line) in &lines {
            if numbers {
                text.push_str(&format!("{number}\t {line}\n"));
            } else {
                text.push_str(&format!("\t {line}\n"));
            }
        }
        return Ok(shell.out_status(name, text.as_bytes()));
    }
    let program: String = lines
        .iter()
        .map(|(_, line)| format!("{line}\n"))
        .collect::<String>();
    edit_and_run(shell, name, &program, editor)
}

/// Handles `fc -s [old=new] [command]`.
fn fc_substitute(shell: &mut Shell, name: &str, rest: &[String], entries: &[String]) -> Flow<i32> {
    let mut replacement: Option<(String, String)> = None;
    let mut selector: Option<&String> = None;
    for argument in rest {
        match argument.split_once('=') {
            Some((old, new)) if replacement.is_none() && selector.is_none() => {
                replacement = Some((old.to_owned(), new.to_owned()));
            }
            _ => selector = Some(argument),
        }
    }
    let command = match selector {
        None => entries.last().cloned(),
        Some(text) => match parse_number(text) {
            Some(number) if number < 0 => {
                let position = i64::try_from(entries.len()).unwrap_or(0) + number;
                usize::try_from(position)
                    .ok()
                    .and_then(|position| entries.get(position).cloned())
            }
            Some(number) => {
                let position = number - i64::try_from(shell.history.base).unwrap_or(1);
                usize::try_from(position)
                    .ok()
                    .and_then(|position| entries.get(position).cloned())
            }
            None => entries
                .iter()
                .rev()
                .find(|entry| entry.starts_with(text.as_str()))
                .cloned(),
        },
    };
    let Some(mut command) = command else {
        shell.builtin_error(name, "no command found");
        return Ok(1);
    };
    if let Some((old, new)) = replacement {
        command = command.replacen(&old, &new, 1);
    }
    shell.err_text(&format!("{command}\n"));
    replace_last_entry(shell, &command);
    shell.run_script_text(&command, false)
}

/// Puts the command that `fc` runs in the place of the line of `fc` itself in
/// the history list.
fn replace_last_entry(shell: &mut Shell, command: &str) {
    if shell.state.options.interactive
        && let Some(last) = shell.history.entries.last_mut()
    {
        last.text = command.trim_end().to_owned();
    }
}

/// Writes the lines to a temporary file, runs the editor on it and runs the
/// lines that the editor leaves.
fn edit_and_run(shell: &mut Shell, name: &str, program: &str, editor: Option<String>) -> Flow<i32> {
    let editor = editor
        .or_else(|| shell.state.vars.get_scalar("FCEDIT"))
        .or_else(|| shell.state.vars.get_scalar("EDITOR"))
        .unwrap_or_else(|| "vi".to_owned());
    let directory = shell
        .state
        .vars
        .get_scalar("TMPDIR")
        .unwrap_or_else(|| "/tmp".to_owned());
    let path = format!(
        "{directory}/bash-fc.{}.{}",
        std::process::id(),
        crate::runtime::unique_number()
    );
    if let Err(error) = std::fs::write(&path, program) {
        shell.builtin_error(
            name,
            &format!("{path}: {}", crate::runtime::exec::os_message(&error)),
        );
        return Ok(1);
    }
    let quoted = crate::runtime::completion::spec::single_quote(&path);
    let status = shell.run_script_text(&format!("{editor} {quoted}"), false);
    let result = match status {
        Ok(0) => match std::fs::read_to_string(&path) {
            Ok(text) => {
                shell.err_text(&text);
                replace_last_entry(shell, &text);
                shell.run_script_text(&text, false)
            }
            Err(_) => Ok(1),
        },
        other => other,
    };
    std::fs::remove_file(&path).ok();
    result
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
