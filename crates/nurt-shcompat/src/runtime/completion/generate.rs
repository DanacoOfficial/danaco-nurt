// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::completion::generate
// Responsibility:   The words that a completion specification offers: actions, patterns, lists, functions and commands.
// Dependencies:     builtins, shell, spec, sys
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The words that a completion specification offers: the actions, the pattern
//! of `-G`, the list of `-W`, the function of `-F` and the command of `-C`.

use std::os::unix::ffi::OsStrExt;

use super::names::{
    BASH_FUNCTIONS, DYNAMIC_ARRAYS, DYNAMIC_VARIABLES, HELP_TOPICS, SET_OPTION_NAMES, SIGNAL_NAMES,
    readline_functions,
};
use super::spec::{ACTIONS, CompSpec, has_option};
use crate::dialect::Dialect;
use crate::flow::Flow;
use crate::pattern::Pattern;
use crate::runtime::builtins::{KEYWORDS, SHOPT_NAMES, names};
use crate::runtime::jobs::JobState;
use crate::runtime::shell::Shell;
use crate::runtime::sys;
use crate::vars::Value;

/// How a generation was started: the arguments that `-F` and `-C` get.
pub(crate) struct Invocation<'a> {
    /// The name of the command whose arguments are completed.
    pub(crate) command: &'a str,
    /// The word that is completed.
    pub(crate) word: &'a str,
    /// The word before it.
    pub(crate) previous: &'a str,
}

/// The result of a generation.
#[derive(Debug, Default)]
pub(crate) struct Generated {
    /// The words, in the order of generation.
    pub(crate) words: Vec<String>,
    /// Set when the function of `-F` returned 124: the specification must be
    /// looked up again, because the function loaded a new one.
    pub(crate) retry: bool,
}

/// Returns the builtins of bash that are on the dialect, sorted as bash lists
/// them.
fn sorted_builtins(shell: &Shell) -> Vec<String> {
    let mut found: Vec<String> = names(shell.state.dialect)
        .into_iter()
        .map(str::to_owned)
        .collect();
    found.sort();
    found
}

/// Returns the names of the files in a directory in the order of the system.
fn directory_names(directory: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| String::from_utf8_lossy(entry.file_name().as_bytes()).into_owned())
        .collect()
}

/// Returns the file names that start with `word`, as the line editor of bash
/// completes them: in the order of the system, with hidden files and without
/// `.` and `..` unless the name part of `word` asks for them.
pub(crate) fn file_matches(shell: &Shell, word: &str, directories_only: bool) -> Vec<String> {
    let (directory, prefix) = match word.rfind('/') {
        Some(slash) => (&word[..=slash], &word[slash + 1..]),
        None => ("", word),
    };
    let home = shell.state.vars.get_scalar("HOME").unwrap_or_default();
    let listing = if directory.is_empty() {
        ".".to_owned()
    } else if let Some(rest) = directory.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else {
        directory.to_owned()
    };
    let mut found = Vec::new();
    let mut names = directory_names(&listing);
    if !prefix.is_empty() && prefix.starts_with('.') && std::fs::read_dir(&listing).is_ok() {
        // `readdir` lists the two special entries; the standard library hides them.
        names.insert(0, "..".to_owned());
        names.insert(0, ".".to_owned());
    }
    for name in names {
        if !name.starts_with(prefix) {
            continue;
        }
        if directories_only && !std::path::Path::new(&format!("{listing}/{name}")).is_dir() {
            continue;
        }
        found.push(format!("{directory}{name}"));
    }
    found
}

/// Returns the commands that the `PATH` offers, in the order of the system.
fn path_commands(shell: &Shell, prefix: &str) -> Vec<String> {
    let mut found = Vec::new();
    let search = shell.state.vars.get_scalar("PATH").unwrap_or_default();
    for directory in search.split(':') {
        let directory = if directory.is_empty() { "." } else { directory };
        for name in directory_names(directory) {
            if name.starts_with(prefix) && sys::access(&format!("{directory}/{name}"), 1) {
                found.push(name);
            }
        }
    }
    found
}

/// Reads the first fields of the lines of a file such as `/etc/passwd`.
fn first_fields(path: &str) -> Vec<String> {
    std::fs::read_to_string(path)
        .map(|text| {
            text.lines()
                .filter(|line| !line.starts_with('#'))
                .filter_map(|line| line.split(':').next())
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Returns the host names of the file that `HOSTFILE` names, `/etc/hosts` by
/// default, in the order of the file.
fn host_names(shell: &Shell) -> Vec<String> {
    let path = shell
        .state
        .vars
        .get_scalar("HOSTFILE")
        .filter(|path| !path.is_empty())
        .unwrap_or_else(|| "/etc/hosts".to_owned());
    std::fs::read_to_string(path)
        .map(|text| {
            text.lines()
                .map(|line| line.split('#').next().unwrap_or(""))
                .flat_map(|line| line.split_whitespace().skip(1).map(str::to_owned))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
}

/// Returns the names of the services of `/etc/services`.
fn service_names() -> Vec<String> {
    std::fs::read_to_string("/etc/services")
        .map(|text| {
            let mut found = Vec::new();
            for line in text.lines() {
                let line = line.split('#').next().unwrap_or("");
                let mut fields = line.split_whitespace();
                if let Some(name) = fields.next() {
                    found.push(name.to_owned());
                    found.extend(fields.skip(1).map(str::to_owned));
                }
            }
            found
        })
        .unwrap_or_default()
}

/// Returns the sorted names of the variables for which `keep` holds. The
/// special variables that the shell computes are listed with `dynamic`.
fn variable_names(
    shell: &Shell,
    dynamic: &[&str],
    keep: impl Fn(&crate::vars::Variable) -> bool,
) -> Vec<String> {
    let mut found: Vec<String> = shell
        .state
        .vars
        .names()
        .into_iter()
        .filter(|name| {
            shell
                .state
                .vars
                .get(name)
                .is_some_and(|variable| variable.value.is_some() && keep(variable))
        })
        .collect();
    if shell.state.dialect == Dialect::Bash {
        found.extend(dynamic.iter().map(|name| (*name).to_owned()));
    }
    found.sort();
    found.dedup();
    found
}

/// Returns the first word of the text of a job, the name that bash offers.
fn job_name(command: &str) -> String {
    command
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// Runs a script from inside a builtin and keeps the line number of the
/// command that called the builtin.
fn run_inner(shell: &mut Shell, script: &str) -> Flow<i32> {
    let line = shell.state.line;
    let result = shell.run_script_text(script, false);
    shell.state.line = line;
    result
}

/// Returns the words of one action, unfiltered.
fn action_words(shell: &Shell, action: &str, word: &str) -> Vec<String> {
    match action {
        "alias" => {
            let mut found: Vec<String> = shell.aliases.keys().cloned().collect();
            found.sort();
            found
        }
        "arrayvar" => variable_names(shell, DYNAMIC_ARRAYS, |variable| {
            matches!(variable.value, Some(Value::Indexed(_) | Value::Assoc(_)))
        }),
        "binding" => readline_functions()
            .into_iter()
            .filter(|name| shell.state.options.interactive || !BASH_FUNCTIONS.contains(name))
            .map(str::to_owned)
            .collect(),
        "builtin" | "enabled" => sorted_builtins(shell)
            .into_iter()
            .filter(|name| !shell.disabled_builtins.contains(name))
            .collect(),
        "disabled" => sorted_builtins(shell)
            .into_iter()
            .filter(|name| shell.disabled_builtins.contains(name))
            .collect(),
        "command" => {
            let mut found: Vec<String> = Vec::new();
            let mut aliases: Vec<String> = shell.aliases.keys().cloned().collect();
            aliases.sort();
            found.extend(aliases);
            found.extend(KEYWORDS.iter().map(|keyword| (*keyword).to_owned()));
            let mut functions: Vec<String> = shell.functions.keys().cloned().collect();
            functions.sort();
            found.extend(functions);
            found.extend(
                sorted_builtins(shell)
                    .into_iter()
                    .filter(|name| !shell.disabled_builtins.contains(name)),
            );
            found.extend(path_commands(shell, word));
            found
        }
        "directory" => file_matches(shell, word, true),
        "file" => file_matches(shell, word, false),
        "export" => variable_names(shell, &[], |variable| variable.exported),
        "function" => {
            let mut found: Vec<String> = shell.functions.keys().cloned().collect();
            found.sort();
            found
        }
        "group" => first_fields("/etc/group"),
        "helptopic" => HELP_TOPICS.iter().map(|name| (*name).to_owned()).collect(),
        "hostname" => host_names(shell),
        "job" => shell
            .jobs
            .all()
            .iter()
            .map(|job| job_name(&job.command))
            .collect(),
        "keyword" => KEYWORDS
            .iter()
            .map(|keyword| (*keyword).to_owned())
            .collect(),
        "running" => shell
            .jobs
            .all()
            .iter()
            .filter(|job| matches!(job.state, JobState::Running))
            .map(|job| job_name(&job.command))
            .collect(),
        "stopped" => shell
            .jobs
            .all()
            .iter()
            .filter(|job| matches!(job.state, JobState::Stopped(_)))
            .map(|job| job_name(&job.command))
            .collect(),
        "service" => service_names(),
        "setopt" => SET_OPTION_NAMES
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
        "shopt" => SHOPT_NAMES.iter().map(|name| (*name).to_owned()).collect(),
        "signal" => SIGNAL_NAMES.iter().map(|name| (*name).to_owned()).collect(),
        "user" => first_fields("/etc/passwd"),
        "variable" => variable_names(shell, DYNAMIC_VARIABLES, |_| true),
        _ => Vec::new(),
    }
}

/// Splits the list of `-W` into words: the shell expands each word without
/// pathname expansion and splits the result at the characters of `IFS`.
pub(crate) fn expand_word_list(shell: &mut Shell, text: &str) -> Flow<Vec<String>> {
    const TEMPORARY: &str = "__nurt_completion_words";
    let separators = shell
        .state
        .vars
        .get_scalar("IFS")
        .unwrap_or_else(|| " \t\n".to_owned());
    let raw: Vec<String> = split_raw_words(text, &separators)
        .iter()
        .map(|word| escape_metacharacters(word))
        .collect();
    let saved_noglob = shell.state.options.noglob;
    shell.state.options.noglob = true;
    let script = format!("{TEMPORARY}=( {}\n)", raw.join(" "));
    let status = run_inner(shell, &script);
    shell.state.options.noglob = saved_noglob;
    let words = match shell
        .state
        .vars
        .get(TEMPORARY)
        .and_then(|v| v.value.clone())
    {
        Some(value) if status.is_ok() => value.values(),
        _ => text.split_whitespace().map(str::to_owned).collect(),
    };
    let _ = shell.state.vars.unset(TEMPORARY);
    Ok(words)
}

/// Splits text at the characters of `separators` that are not quoted.
fn split_raw_words(text: &str, separators: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    // The closing characters of the `$(`, `$((` and `${` constructs that are open.
    let mut closers: Vec<char> = Vec::new();
    let mut backquoted = false;
    let mut previous = '\0';
    for c in text.chars() {
        let before = previous;
        previous = c;
        if escaped {
            escaped = false;
            current.push(c);
            continue;
        }
        if quote != Some('\'') && inside_construct(c, before, &mut closers, &mut backquoted) {
            current.push(c);
            continue;
        }
        match (c, quote) {
            ('\\', None | Some('"')) => {
                escaped = true;
                current.push(c);
            }
            ('\'' | '"', None) => {
                quote = Some(c);
                current.push(c);
            }
            ('\'', Some('\'')) | ('"', Some('"')) => {
                quote = None;
                current.push(c);
            }
            (c, None) if separators.contains(c) => {
                if !current.is_empty() || !c.is_whitespace() {
                    words.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(c),
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// Follows the constructs `$(`, `$((`, `${` and the backquotes while text is
/// split; returns true when `c` belongs to one of them and must be kept as it is.
fn inside_construct(c: char, before: char, closers: &mut Vec<char>, backquoted: &mut bool) -> bool {
    if let Some(&closer) = closers.last() {
        if c == closer {
            closers.pop();
        } else if c == '(' && closer == ')' {
            closers.push(')');
        } else if c == '{' && before == '$' {
            closers.push('}');
        }
        return true;
    }
    if before == '$' && (c == '(' || c == '{') {
        closers.push(if c == '(' { ')' } else { '}' });
        return true;
    }
    if c == '`' {
        *backquoted = !*backquoted;
        return true;
    }
    *backquoted
}

/// Puts a backslash before the unquoted characters that the shell would read
/// as operators, white space or the start of a comment.
fn escape_metacharacters(word: &str) -> String {
    let mut out = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0usize;
    let mut previous = None;
    for (index, c) in word.char_indices() {
        let literal = quote.is_none() && !escaped && depth == 0;
        if escaped {
            escaped = false;
        } else if depth > 0 {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
        } else {
            match (c, quote) {
                ('\\', None | Some('"')) => escaped = true,
                ('\'' | '"', None) => quote = Some(c),
                ('\'', Some('\'')) | ('"', Some('"')) => quote = None,
                ('(', None) if matches!(previous, Some('$' | '<' | '>')) => depth = 1,
                _ => {}
            }
        }
        let operator = literal
            && (matches!(
                c,
                '&' | ';' | '|' | '<' | '>' | '(' | ')' | ' ' | '\t' | '\n'
            ) || (c == '#' && index == 0))
            && !(depth == 1 && matches!(previous, Some('$' | '<' | '>')) && c == '(');
        if operator {
            out.push('\\');
        }
        out.push(c);
        previous = Some(c);
    }
    out
}

/// Runs the function of `-F` and returns the words of `COMPREPLY`.
fn function_words(
    shell: &mut Shell,
    function: &str,
    call: &Invocation<'_>,
    retry: &mut bool,
) -> Flow<Vec<String>> {
    let Some(body) = shell.functions.get(function).cloned() else {
        shell.error(&format!("completion: function `{function}' not found"));
        return Ok(Vec::new());
    };
    let _ = shell.state.vars.unset("COMPREPLY");
    let status = shell.call_function(
        function,
        &body,
        vec![
            call.command.to_owned(),
            call.word.to_owned(),
            call.previous.to_owned(),
        ],
    )?;
    if status == 124 {
        *retry = true;
    }
    let words = shell
        .state
        .vars
        .get("COMPREPLY")
        .and_then(|variable| variable.value.clone())
        .map(|value| value.values())
        .unwrap_or_default();
    let _ = shell.state.vars.unset("COMPREPLY");
    Ok(words)
}

/// Runs the command of `-C` and returns the lines that it prints.
fn command_words(shell: &mut Shell, command: &str, call: &Invocation<'_>) -> Flow<Vec<String>> {
    const TEMPORARY: &str = "__nurt_completion_output";
    let quote = super::spec::single_quote;
    let script = format!(
        "{TEMPORARY}=$({command} {} {} {})",
        quote(call.command),
        quote(call.word),
        quote(call.previous)
    );
    run_inner(shell, &script)?;
    let output = shell.state.vars.get_scalar(TEMPORARY).unwrap_or_default();
    let _ = shell.state.vars.unset(TEMPORARY);
    Ok(output
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect())
}

/// Applies the filter of `-X`: a pattern that starts with `!` keeps the words
/// that match, any other removes them; `&` stands for the word being completed.
fn apply_filter(words: Vec<String>, filter: &str, current: &str) -> Vec<String> {
    let (keep_matches, pattern) = match filter.strip_prefix('!') {
        Some(rest) => (true, rest),
        None => (false, filter),
    };
    let mut expanded = String::new();
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('&') => expanded.push('&'),
                Some(other) => {
                    expanded.push('\\');
                    expanded.push(other);
                }
                None => expanded.push('\\'),
            },
            '&' => expanded.push_str(current),
            other => expanded.push(other),
        }
    }
    let compiled = Pattern::parse(&expanded, true, false);
    words
        .into_iter()
        .filter(|candidate| compiled.matches(candidate) == keep_matches)
        .collect()
}

/// Generates the words of a specification for the word being completed.
pub(crate) fn generate(
    shell: &mut Shell,
    spec: &CompSpec,
    call: &Invocation<'_>,
) -> Flow<Generated> {
    let mut result = Generated::default();
    let word = call.word;
    let mut found: Vec<String> = Vec::new();
    for (index, (action, _)) in ACTIONS.iter().enumerate() {
        if spec.actions & (1 << index) == 0 {
            continue;
        }
        let mut words = action_words(shell, action, word);
        if !matches!(*action, "directory" | "file") {
            words.retain(|candidate| candidate.starts_with(word));
        }
        found.extend(words);
    }
    if let Some(glob) = &spec.glob {
        found.extend(crate::glob::expand(
            glob,
            &crate::glob::GlobOptions::default(),
        ));
    }
    if let Some(list) = &spec.words {
        let mut words = expand_word_list(shell, list)?;
        words.retain(|candidate| candidate.starts_with(word));
        found.extend(words);
    }
    if let Some(function) = &spec.function
        && !function.is_empty()
    {
        found.extend(function_words(shell, function, call, &mut result.retry)?);
    }
    if let Some(command) = &spec.command
        && !command.is_empty()
    {
        found.extend(command_words(shell, command, call)?);
    }
    if let Some(filter) = &spec.filter {
        found = apply_filter(found, filter, word);
    }
    if found.is_empty() && has_option(spec.options, "dirnames") {
        found = file_matches(shell, word, true);
    }
    if has_option(spec.options, "plusdirs") {
        found.extend(file_matches(shell, word, true));
    }
    if spec.prefix.is_some() || spec.suffix.is_some() {
        let prefix = spec.prefix.clone().unwrap_or_default();
        let suffix = spec.suffix.clone().unwrap_or_default();
        found = found
            .into_iter()
            .map(|candidate| format!("{prefix}{candidate}{suffix}"))
            .collect();
    }
    result.words = found;
    Ok(result)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
