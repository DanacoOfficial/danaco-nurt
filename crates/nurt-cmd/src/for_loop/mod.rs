// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::for_loop
// Responsibility:   Execution of the cmd.exe command for in all its forms.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution of the `cmd.exe` command `for`.
//!
//! | Form | Values of the loop variable |
//! |---|---|
//! | `for %i in (set)` | each item of the set; an item with `*` or `?` stands for the files it matches |
//! | `for /d %i in (set)` | as above, but a wildcard item stands for the directories it matches |
//! | `for /r [root] %i in (set)` | each item of the set in the root directory (default: the current directory) and in every directory below it, as a full path |
//! | `for /l %i in (start,step,end)` | the numbers from `start` to `end` by `step` |
//! | `for /f ["options"] %i in (source)` | the tokens of the lines of files, of a text or of the output of a command (see [`options`]) |
//!
//! The body is the command after `do`. For each value the loop variable is
//! put into a copy of the body (phase 4 of `cmd.exe`): every `%x` and every
//! `%~<modifiers>x` that names a variable of the loop is replaced in the text
//! of the commands, the targets of the redirections and the operands of `if`,
//! also in a nested `for`. A variable of `for /f` whose token is missing in
//! the line gets the empty text, as in `cmd.exe`, so the idiom
//! `for /f "tokens=1,*" %%a in ("%list%") do set "list=%%b"` ends. The
//! name of a loop variable is one character and is case sensitive.
//!
//! The copy runs like any command: it is displayed when echo is on and the
//! command does not begin with `@`, and a `goto`, `exit` or `exit /b` in it
//! ends the loop. Ctrl+C is checked before each iteration. The loop itself
//! leaves the ERRORLEVEL to the commands of its body.

pub(crate) mod options;

use std::path::{Path, PathBuf};

use crate::expand::modifiers::{apply_modifiers, parse_reference};
use crate::interp::{Flow, Interpreter, Io, LEVEL_FAILURE, LEVEL_SYNTAX, render};
use crate::native::glob;
use crate::parse::ast::{
    Block, Command, CommandKind, Compound, Condition, ForCommand, ForKind, IfCommand, Redirection,
    RedirectionKind, SimpleCommand,
};
use crate::pattern;

use options::{ForFOptions, tokenize_line};

/// Message of `for /f` when a file of the source cannot be read.
fn file_not_found(name: &str) -> String {
    format!("The system cannot find the file {name}.")
}

/// Values of the loop variables of one iteration: name and value.
type Bindings = Vec<(char, String)>;

/// Runs a `for` command. This is the value of the `for_runner` of the
/// interpreter.
pub(crate) fn run_for(interpreter: &mut Interpreter, statement: &ForCommand) -> Flow {
    let Some(set) = interpreter.delayed(&statement.set) else {
        return Flow::Next;
    };
    match &statement.kind {
        ForKind::Items => run_items(interpreter, statement, &set, false),
        ForKind::Directories => run_items(interpreter, statement, &set, true),
        ForKind::Recursive { root } => run_recursive(interpreter, statement, &set, root.as_deref()),
        ForKind::Numeric => run_numeric(interpreter, statement, &set),
        ForKind::Lines { options } => run_lines(interpreter, statement, &set, options.as_deref()),
    }
}

/// Runs the body once with `bindings`. Returns the flow of the body; a flow
/// other than [`Flow::Next`] ends the loop.
fn iterate(interpreter: &mut Interpreter, statement: &ForCommand, bindings: &Bindings) -> Flow {
    if let Some(flow) = interpreter.poll_interrupt() {
        return flow;
    }
    let body = substitute_command(&statement.body, &|text| {
        substitute_text(interpreter, text, bindings)
    });
    let text = render::render(&body);
    interpreter.show_command(&body, &text);
    interpreter.execute(&body)
}

/// Splits the set of a `for` into its items. Items are separated by blanks,
/// `,`, `;` and `=`; a double-quoted part belongs to its item with the quotes.
pub(crate) fn split_set(set: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in set.chars() {
        if c == '"' {
            quoted = !quoted;
            current.push(c);
            continue;
        }
        if !quoted && matches!(c, ' ' | '\t' | ',' | ';' | '=') {
            if !current.is_empty() {
                items.push(std::mem::take(&mut current));
            }
            continue;
        }
        current.push(c);
    }
    if !current.is_empty() {
        items.push(current);
    }
    items
}

/// The current directory of the process, or `.` when it cannot be read.
fn current_directory() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Names of the entries of `directory` that `name_pattern` selects, sorted
/// without regard to case; directories only or files only.
fn matching_entries(directory: &Path, name_pattern: &str, directories: bool) -> Vec<String> {
    let names = if directories {
        glob::list_dirs(directory)
    } else {
        glob::list_files(directory)
    };
    names
        .into_iter()
        .filter(|name| pattern::matches(name_pattern, name, None))
        .collect()
}

/// `for` and `for /d`: an item without wildcards is the value itself; an item
/// with wildcards stands for the files (or, with `/d`, the directories) it
/// matches, each written with the directory part of the item.
fn run_items(
    interpreter: &mut Interpreter,
    statement: &ForCommand,
    set: &str,
    directories: bool,
) -> Flow {
    let cwd = current_directory();
    for item in split_set(set) {
        let values = if pattern::has_wildcards(&item) {
            let unquoted = item.trim_matches('"');
            let (directory_part, name_pattern) = pattern::split_dir_and_pattern(unquoted);
            let directory = if directory_part.is_empty() {
                cwd.clone()
            } else {
                glob::resolve(&cwd, directory_part)
            };
            matching_entries(&directory, name_pattern, directories)
                .into_iter()
                .map(|name| format!("{directory_part}{name}"))
                .collect()
        } else {
            vec![item]
        };
        for value in values {
            let flow = iterate(interpreter, statement, &vec![(statement.variable, value)]);
            if flow != Flow::Next {
                return flow;
            }
        }
    }
    Flow::Next
}

/// The directory and all the directories below it, depth first in the order
/// of `cmd.exe`: a directory before its subdirectories, names sorted without
/// regard to case.
fn walk_directories(root: &Path, found: &mut Vec<PathBuf>) {
    found.push(root.to_path_buf());
    for name in glob::list_dirs(root) {
        walk_directories(&root.join(name), found);
    }
}

/// `for /r`: each item of the set in the root and in every directory below
/// it. A wildcard item stands for the matching files of each directory; the
/// item `.` stands for the directory itself (`dir\.`); any other item is
/// joined to the directory whether the file exists or not.
fn run_recursive(
    interpreter: &mut Interpreter,
    statement: &ForCommand,
    set: &str,
    root: Option<&str>,
) -> Flow {
    let cwd = current_directory();
    let root_path = match root {
        Some(text) => glob::resolve(&cwd, text.trim_matches('"')),
        None => cwd,
    };
    let mut directories = Vec::new();
    walk_directories(&root_path, &mut directories);
    let items = split_set(set);
    let separator = std::path::MAIN_SEPARATOR;
    for directory in directories {
        let shown = directory.display().to_string();
        let shown = shown.trim_end_matches(['\\', '/']);
        for item in &items {
            let unquoted = item.trim_matches('"');
            let values: Vec<String> = if pattern::has_wildcards(unquoted) {
                matching_entries(&directory, unquoted, false)
                    .into_iter()
                    .map(|name| format!("{shown}{separator}{name}"))
                    .collect()
            } else {
                vec![format!("{shown}{separator}{unquoted}")]
            };
            for value in values {
                let flow = iterate(interpreter, statement, &vec![(statement.variable, value)]);
                if flow != Flow::Next {
                    return flow;
                }
            }
        }
    }
    Flow::Next
}

/// Reads a number of `for /l` as `cmd.exe` does: leading decimal digits with
/// an optional sign; anything else, or nothing, is 0.
fn loop_number(text: &str) -> i64 {
    let text = text.trim();
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    let value = digits.parse::<i64>().unwrap_or(0).min(i64::from(i32::MAX));
    if negative { -value } else { value }
}

/// `for /l`: the numbers from the start to the end by the step. A step of 0
/// repeats the start for ever while the start is not past the end, as in
/// `cmd.exe`; Ctrl+C ends it.
fn run_numeric(interpreter: &mut Interpreter, statement: &ForCommand, set: &str) -> Flow {
    let items = split_set(set);
    let start = items.first().map_or(0, |text| loop_number(text));
    let step = items.get(1).map_or(0, |text| loop_number(text));
    let end = items.get(2).map_or(0, |text| loop_number(text));
    let mut value = start;
    loop {
        let inside = if step >= 0 {
            value <= end
        } else {
            value >= end
        };
        if !inside {
            return Flow::Next;
        }
        let flow = iterate(
            interpreter,
            statement,
            &vec![(statement.variable, value.to_string())],
        );
        if flow != Flow::Next {
            return flow;
        }
        value = match value.checked_add(step) {
            Some(next) => next,
            None => return Flow::Next,
        };
    }
}

/// The source of `for /f`.
enum Source {
    /// The names of files whose lines are read.
    Files(Vec<String>),
    /// A text that is the only line.
    Text(String),
    /// A command whose standard output gives the lines.
    Command(String),
}

/// Recognises the source of `for /f` from the set and the `usebackq` option.
fn source_of(set: &str, usebackq: bool) -> Source {
    let trimmed = set.trim_matches([' ', '\t']);
    let inner = |open: char| {
        trimmed
            .strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(open))
            .map(str::to_owned)
    };
    if usebackq {
        if let Some(command) = inner('`') {
            return Source::Command(command);
        }
        if let Some(text) = inner('\'') {
            return Source::Text(text);
        }
        return Source::Files(
            split_set(trimmed)
                .into_iter()
                .map(|name| name.trim_matches('"').to_owned())
                .collect(),
        );
    }
    if let Some(command) = inner('\'') {
        return Source::Command(command);
    }
    if let Some(text) = inner('"') {
        return Source::Text(text);
    }
    Source::Files(split_set(trimmed))
}

/// Runs `command` as `cmd /C` does in a copy of the interpreter and returns
/// its standard output. The standard error stays the one of the loop. The
/// line of the loop has already lost its escaping carets, as in `cmd.exe`:
/// `'echo a^& echo b'` runs two commands.
fn command_output(interpreter: &mut Interpreter, command: &str) -> String {
    let mut captured = Io::captured("");
    captured.io.copy_from(2, interpreter.io(), 2);
    let mut child = interpreter.fork(captured.io);
    let _ = child.run_command_line(&crate::parse::lexer::strip_carets(command));
    String::from_utf8_lossy(&captured.stdout.contents()).into_owned()
}

/// Splits text into lines; `\r\n` and `\n` end a line.
fn lines_of(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_owned())
        .collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    lines
}

/// `for /f`: reads the lines of the source, skips the first lines given by
/// `skip=`, splits each line into tokens and runs the body with the tokens in
/// the loop variables.
fn run_lines(
    interpreter: &mut Interpreter,
    statement: &ForCommand,
    set: &str,
    options_text: Option<&str>,
) -> Flow {
    // The options are written in quotation marks: `for /f "tokens=1,3" ...`.
    let options_text = options_text.map(|text| {
        text.strip_prefix('"')
            .map(|inner| inner.strip_suffix('"').unwrap_or(inner))
            .unwrap_or(text)
    });
    let options = match ForFOptions::parse(options_text.unwrap_or("")) {
        Ok(options) => options,
        Err(error) => {
            interpreter.write_error(&error.message());
            interpreter.set_error_level(LEVEL_SYNTAX);
            interpreter.status = LEVEL_SYNTAX;
            return Flow::Abort;
        }
    };
    let Some(names) = options.variable_names(statement.variable) else {
        return interpreter.syntax_error();
    };
    let lines = match source_of(set, options.usebackq) {
        Source::Text(text) => vec![text],
        Source::Command(command) => lines_of(&command_output(interpreter, &command)),
        Source::Files(files) => {
            let cwd = current_directory();
            let mut lines = Vec::new();
            for name in files {
                let unquoted = name.trim_matches('"');
                match std::fs::read(glob::resolve(&cwd, unquoted)) {
                    Ok(bytes) => {
                        let text = String::from_utf8_lossy(&bytes);
                        let read = lines_of(&text);
                        lines.extend(
                            read.into_iter()
                                .skip(usize::try_from(options.skip).unwrap_or(usize::MAX)),
                        );
                    }
                    Err(_) => {
                        interpreter.write_error(&file_not_found(unquoted));
                        return interpreter.finish(LEVEL_FAILURE);
                    }
                }
            }
            return run_tokens(interpreter, statement, &options, &names, &lines);
        }
    };
    let skipped: Vec<String> = lines
        .into_iter()
        .skip(usize::try_from(options.skip).unwrap_or(usize::MAX))
        .collect();
    run_tokens(interpreter, statement, &options, &names, &skipped)
}

/// Runs the body for each line that has the selected tokens.
fn run_tokens(
    interpreter: &mut Interpreter,
    statement: &ForCommand,
    options: &ForFOptions,
    names: &[char],
    lines: &[String],
) -> Flow {
    for line in lines {
        let Some(tokens) = tokenize_line(line, options) else {
            continue;
        };
        let bindings: Bindings = names
            .iter()
            .copied()
            .zip(tokens.into_iter().chain(std::iter::repeat(String::new())))
            .collect();
        let flow = iterate(interpreter, statement, &bindings);
        if flow != Flow::Next {
            return flow;
        }
    }
    Flow::Next
}

/// Replaces the references to the loop variables in `text`: `%x` and
/// `%~<modifiers>x`, where `x` is a name in `bindings`. Other `%` are kept.
fn substitute_text(interpreter: &Interpreter, text: &str, bindings: &Bindings) -> String {
    if bindings.is_empty() || !text.contains('%') {
        return text.to_owned();
    }
    let value_of = |name: char| {
        bindings
            .iter()
            .find(|(bound, _)| *bound == name)
            .map(|(_, value)| value.as_str())
    };
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find('%') {
        result.push_str(&rest[..position]);
        let after = &rest[position + 1..];
        if let Some(modified) = after.strip_prefix('~') {
            let is_target = |c: char| value_of(c).is_some();
            if let Some(reference) = parse_reference(modified, &is_target) {
                let value = value_of(reference.target).unwrap_or("");
                result.push_str(&apply_modifiers(
                    value,
                    &reference.modifiers,
                    &interpreter.paths,
                    &interpreter.env,
                    &interpreter.dynamic,
                ));
                let consumed: usize = modified
                    .chars()
                    .take(reference.length)
                    .map(char::len_utf8)
                    .sum();
                rest = &modified[consumed..];
                continue;
            }
        }
        if let Some(name) = after.chars().next()
            && let Some(value) = value_of(name)
        {
            result.push_str(value);
            rest = &after[name.len_utf8()..];
            continue;
        }
        result.push('%');
        rest = after;
    }
    result.push_str(rest);
    result
}

/// A copy of `command` with `change` applied to every text that phase 4
/// reads: names and arguments, targets of redirections, operands of `if`,
/// sets, roots and options of a nested `for`.
pub(crate) fn substitute_command(command: &Command, change: &dyn Fn(&str) -> String) -> Command {
    let kind = match &command.kind {
        CommandKind::Simple(simple) => CommandKind::Simple(SimpleCommand {
            name: change(&simple.name),
            arguments: change(&simple.arguments),
            redirections: substitute_redirections(&simple.redirections, change),
        }),
        CommandKind::Rem(text) => CommandKind::Rem(text.clone()),
        CommandKind::Block(block) => CommandKind::Block(Block {
            commands: block
                .commands
                .iter()
                .map(|inner| substitute_command(inner, change))
                .collect(),
            redirections: substitute_redirections(&block.redirections, change),
        }),
        CommandKind::If(statement) => CommandKind::If(IfCommand {
            case_insensitive: statement.case_insensitive,
            negated: statement.negated,
            condition: substitute_condition(&statement.condition, change),
            then_branch: Box::new(substitute_command(&statement.then_branch, change)),
            else_branch: statement
                .else_branch
                .as_ref()
                .map(|branch| Box::new(substitute_command(branch, change))),
        }),
        CommandKind::For(statement) => CommandKind::For(ForCommand {
            kind: match &statement.kind {
                ForKind::Recursive { root } => ForKind::Recursive {
                    root: root.as_deref().map(change),
                },
                ForKind::Lines { options } => ForKind::Lines {
                    options: options.as_deref().map(change),
                },
                other => other.clone(),
            },
            variable: statement.variable,
            set: change(&statement.set),
            body: Box::new(substitute_command(&statement.body, change)),
        }),
        CommandKind::Compound(compound) => CommandKind::Compound(Compound {
            operator: compound.operator,
            left: Box::new(substitute_command(&compound.left, change)),
            right: Box::new(substitute_command(&compound.right, change)),
        }),
    };
    Command {
        silent: command.silent,
        kind,
    }
}

/// Applies the change to the text of every redirection.
fn substitute_redirections(
    redirections: &[Redirection],
    change: &dyn Fn(&str) -> String,
) -> Vec<Redirection> {
    redirections
        .iter()
        .map(|redirection| Redirection {
            handle: redirection.handle,
            kind: match &redirection.kind {
                RedirectionKind::Read(target) => RedirectionKind::Read(change(target)),
                RedirectionKind::Write(target) => RedirectionKind::Write(change(target)),
                RedirectionKind::Append(target) => RedirectionKind::Append(change(target)),
                other => other.clone(),
            },
        })
        .collect()
}

/// Applies the change to the text of the condition.
fn substitute_condition(condition: &Condition, change: &dyn Fn(&str) -> String) -> Condition {
    match condition {
        Condition::Compare {
            left,
            operator,
            right,
        } => Condition::Compare {
            left: change(left),
            operator: *operator,
            right: change(right),
        },
        Condition::Exist(text) => Condition::Exist(change(text)),
        Condition::Defined(text) => Condition::Defined(change(text)),
        Condition::ErrorLevel(text) => Condition::ErrorLevel(change(text)),
        Condition::CmdExtVersion(text) => Condition::CmdExtVersion(change(text)),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert by unwrapping")]
mod tests {
    use super::*;

    /// Covers the case: a set splits at blanks commas semicolons and equals outside quotes.
    #[test]
    fn a_set_splits_at_blanks_commas_semicolons_and_equals_outside_quotes() {
        assert_eq!(
            split_set("a,b;c=d  \"e f\""),
            vec!["a", "b", "c", "d", "\"e f\""]
        );
        assert!(split_set("  ").is_empty());
    }

    /// Covers the case: numbers of for l read leading digits.
    #[test]
    fn numbers_of_for_l_read_leading_digits() {
        assert_eq!(loop_number("12abc"), 12);
        assert_eq!(loop_number("-3"), -3);
        assert_eq!(loop_number("x"), 0);
        assert_eq!(loop_number(""), 0);
    }

    #[test]
    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    /// Covers the case: the source of a for loop with the f option depends on the quotes and the usebackq option.
    fn the_source_of_for_f_depends_on_the_quotes_and_usebackq() {
        assert!(matches!(source_of("'dir /b'", false), Source::Command(c) if c == "dir /b"));
        assert!(matches!(source_of("\"a b\"", false), Source::Text(t) if t == "a b"));
        assert!(matches!(source_of("a.txt b.txt", false), Source::Files(f) if f.len() == 2));
        assert!(matches!(source_of("`dir`", true), Source::Command(c) if c == "dir"));
        assert!(matches!(source_of("'text'", true), Source::Text(t) if t == "text"));
        assert!(
            matches!(source_of("\"my file.txt\"", true), Source::Files(f) if f == vec!["my file.txt"])
        );
    }

    /// Covers the case: lines end at crlf or lf.
    #[test]
    fn lines_end_at_crlf_or_lf() {
        assert_eq!(lines_of("a\r\nb\nc"), vec!["a", "b", "c"]);
        assert_eq!(lines_of("a\n"), vec!["a"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
