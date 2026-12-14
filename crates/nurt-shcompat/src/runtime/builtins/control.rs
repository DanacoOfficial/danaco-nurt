// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::control
// Responsibility:   Builtins that control the shell: eval, source, exec, command, type, hash, trap, umask and others.
// Dependencies:     builtins, exec, shell, sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Builtins that control the shell: `eval`, `source`, `exec`, `command`,
//! `type`, `hash`, `trap`, `umask`, `ulimit`, `alias` and others.

use std::collections::BTreeMap;
use std::os::unix::process::CommandExt;
use std::process::Command as Process;

use super::jobcontrol::signal_listing;
use super::{KEYWORDS, invalid_option, is_special, lookup, names, parse_flags, print_usage};
use crate::dialect::Dialect;
use crate::expand::quote_for_reuse;
use crate::flow::{Flow, Interrupt};
use crate::runtime::exec::{Lookup, os_message};
use crate::runtime::shell::{Frame, Shell, TrapKey};
use crate::runtime::sys::{self, Disposition, Limit};

/// The builtin `eval`.
pub(crate) fn eval(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut args = args;
    if let Some(first) = args.first() {
        if first == "--" {
            args = args.get(1..).unwrap_or_default();
        } else if shell.state.dialect == Dialect::Bash && first.len() > 1 && first.starts_with('-')
        {
            let option = first.chars().nth(1).unwrap_or('-');
            return Ok(super::invalid_option(shell, name, option));
        }
    }
    let text = args.join(" ");
    if text.trim().is_empty() {
        return Ok(0);
    }
    shell.enter_nesting("eval")?;
    let line = shell.state.line;
    let label = std::mem::replace(&mut shell.state.syntax_label, "eval".to_owned());
    shell.state.next_text_line = line;
    let result = shell.run_script_text(&text, false);
    shell.state.syntax_label = label;
    shell.state.line = line;
    shell.leave_nesting();
    result
}

/// Finds the file for the source builtin.
fn find_source_file(shell: &Shell, file: &str, search_path: bool) -> Option<String> {
    let readable = |candidate: &str| {
        let path = std::path::Path::new(candidate);
        path.exists() && !path.is_dir()
    };
    if file.contains('/') || !search_path {
        return readable(file).then(|| file.to_owned());
    }
    if let Some(path) = shell.state.vars.get_scalar("PATH") {
        for directory in path.split(':') {
            let directory = if directory.is_empty() { "." } else { directory };
            let candidate = format!("{directory}/{file}");
            if readable(&candidate) {
                return Some(candidate);
            }
        }
    }
    readable(file).then(|| file.to_owned())
}

/// The builtins `.` and `source`.
pub(crate) fn source(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let Some(file) = args.first() else {
        shell.builtin_error(name, "filename argument required");
        print_usage(shell, name);
        return Ok(2);
    };
    if shell.state.options.restricted && file.contains('/') {
        shell.builtin_error(name, &format!("{file}: restricted"));
        return Ok(1);
    }
    let search = name == "."
        || shell.state.options.shopt("sourcepath")
        || shell.state.dialect == Dialect::Sh;
    let bash = shell.state.dialect == Dialect::Bash;
    let Some(path) = find_source_file(shell, file, search) else {
        if bash && std::path::Path::new(file).is_dir() {
            shell.builtin_error(name, &format!("{file}: is a directory"));
        } else if bash {
            shell.error(&format!("{file}: No such file or directory"));
        } else {
            shell.builtin_error(name, &format!("{file}: No such file or directory"));
        }
        if !bash && !shell.state.options.interactive {
            // A POSIX shell ends when the file of `.` cannot be found.
            return Err(Interrupt::Exit(2));
        }
        return Ok(1);
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            shell.builtin_error(name, &format!("{path}: {}", os_message(&error)));
            return Ok(1);
        }
    };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    shell.enter_nesting("source")?;
    let saved_positional = if args.len() > 1 && bash {
        Some(std::mem::replace(
            &mut shell.state.positional,
            args.get(1..).unwrap_or_default().to_vec(),
        ))
    } else {
        None
    };
    shell.source_names.push(path.clone());
    shell.frames.push(Frame {
        function: "source".to_owned(),
        call_line: shell.state.line,
        source: path,
        saved_options: None,
    });
    shell.update_call_arrays();
    let line = shell.state.line;
    let label = std::mem::take(&mut shell.state.syntax_label);
    let previous_name = shell
        .state
        .source_name
        .replace(shell.source_names.last().cloned().unwrap_or_default());
    let result = shell.run_script_text(&text, false);
    let trap_outcome = match &result {
        Ok(status) | Err(Interrupt::Return(status)) => shell.run_return_trap(*status),
        Err(_) => Ok(()),
    };
    shell.state.source_name = previous_name;
    shell.state.syntax_label = label;
    shell.state.line = line;
    shell.frames.pop();
    shell.source_names.pop();
    shell.update_call_arrays();
    if let Some(saved) = saved_positional {
        shell.state.positional = saved;
    }
    shell.leave_nesting();
    trap_outcome?;
    match result {
        Err(Interrupt::Return(status)) => Ok(status),
        other => other,
    }
}

/// The builtin `exec`.
pub(crate) fn exec(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    if shell.state.options.restricted {
        shell.builtin_error(name, "restricted");
        return Ok(1);
    }
    let mut clear = false;
    let mut login = false;
    let mut argv0: Option<String> = None;
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        match argument.as_str() {
            "--" => {
                index += 1;
                break;
            }
            "-c" => clear = true,
            "-l" => login = true,
            "-a" => {
                index += 1;
                match args.get(index) {
                    Some(value) => argv0 = Some(value.clone()),
                    None => {
                        shell.builtin_error(name, "-a: option requires an argument");
                        return Ok(2);
                    }
                }
            }
            other if other.starts_with('-') && other.len() > 1 => {
                return Ok(invalid_option(
                    shell,
                    name,
                    other.chars().nth(1).unwrap_or('-'),
                ));
            }
            _ => break,
        }
        index += 1;
    }
    let rest = args.get(index..).unwrap_or_default();
    let Some(command) = rest.first() else {
        return Ok(0);
    };
    let fatal = !shell.state.options.interactive && !shell.state.options.shopt("execfail");
    let path = match shell.find_command(command, false) {
        Lookup::Found(path) => path,
        Lookup::NotFound => {
            if command.contains('/') {
                // A path that does not exist is reported by the system call.
                shell.error(&format!("{command}: No such file or directory"));
            } else {
                shell.builtin_error(name, &format!("{command}: not found"));
            }
            return if fatal {
                Err(Interrupt::Exit(127))
            } else {
                Ok(127)
            };
        }
        Lookup::NotExecutable(path) => {
            if std::path::Path::new(&path).is_dir() {
                let absolute = match std::env::current_dir() {
                    Ok(directory) if !path.starts_with('/') => directory
                        .join(path.trim_start_matches("./"))
                        .to_string_lossy()
                        .into_owned(),
                    _ => path.clone(),
                };
                shell.error(&format!("{absolute}: Is a directory"));
            } else {
                shell.builtin_error(name, &format!("{path}: cannot execute: Permission denied"));
            }
            return if fatal {
                Err(Interrupt::Exit(126))
            } else {
                Ok(126)
            };
        }
    };
    let mut environment: BTreeMap<String, String> = if clear {
        BTreeMap::new()
    } else {
        shell.state.vars.exported().into_iter().collect()
    };
    // The program replaces this shell, so the level of nesting drops by one.
    if let Some(level) = environment
        .get("SHLVL")
        .and_then(|text| text.trim().parse::<i64>().ok())
    {
        environment.insert("SHLVL".to_owned(), (level - 1).max(0).to_string());
    }
    let mut display = argv0.unwrap_or_else(|| command.clone());
    if login {
        display.insert(0, '-');
    }
    if shell.state.options.interactive {
        for signal in [
            libc::SIGINT,
            libc::SIGQUIT,
            libc::SIGTSTP,
            libc::SIGTTIN,
            libc::SIGTTOU,
        ] {
            sys::set_signal(signal, Disposition::Default).ok();
        }
    }
    let error = Process::new(&path)
        .arg0(&display)
        .args(rest.get(1..).unwrap_or_default())
        .env_clear()
        .envs(&environment)
        .exec();
    if error.raw_os_error() == Some(libc::ENOEXEC)
        && let Ok(bytes) = std::fs::read(&path)
    {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        shell.state.positional = rest.get(1..).unwrap_or_default().to_vec();
        shell.state.arg0 = path;
        let result = shell.run_script_text(&text, true);
        let status = shell.interrupt_status(result);
        return Err(Interrupt::Exit(status));
    }
    shell.builtin_error(name, &format!("{path}: {}", os_message(&error)));
    let status = if error.kind() == std::io::ErrorKind::NotFound {
        127
    } else {
        126
    };
    if fatal {
        Err(Interrupt::Exit(status))
    } else {
        Ok(status)
    }
}

/// What a name means to the shell.
enum Meaning {
    Alias(String),
    Keyword,
    Function(String),
    Builtin,
    File(String),
}

/// Returns the meanings of the word as a command.
fn meanings(shell: &mut Shell, word: &str, all: bool, path_only: bool) -> Vec<Meaning> {
    let mut found = Vec::new();
    if !path_only {
        if let Some(value) = shell.aliases.get(word) {
            found.push(Meaning::Alias(value.clone()));
        }
        let bash_only = matches!(
            word,
            "[[" | "]]" | "function" | "select" | "coproc" | "time"
        );
        if KEYWORDS.contains(&word) && (shell.state.dialect == Dialect::Bash || !bash_only) {
            found.push(Meaning::Keyword);
        }
        if let Some(body) = shell.functions.get(word) {
            found.push(Meaning::Function(crate::format::function_listing(
                word, body,
            )));
        }
        if lookup(word, shell.state.dialect).is_some() && !shell.disabled_builtins.contains(word) {
            found.push(Meaning::Builtin);
        }
    }
    if all || found.is_empty() || path_only {
        if word.contains('/') {
            if let Lookup::Found(path) = shell.find_command(word, false) {
                found.push(Meaning::File(path));
            }
        } else {
            let search = shell.state.vars.get_scalar("PATH").unwrap_or_default();
            for directory in search.split(':') {
                let directory = if directory.is_empty() { "." } else { directory };
                let candidate = format!("{directory}/{word}");
                if matches!(shell.find_command(&candidate, false), Lookup::Found(_)) {
                    found.push(Meaning::File(candidate));
                    if !all {
                        break;
                    }
                }
            }
        }
    }
    found
}

/// Describes a meaning of `word` in the wording of the dialect of the shell.
fn describe(shell: &Shell, word: &str, meaning: &Meaning, verbose: bool) -> String {
    if shell.state.dialect == Dialect::Sh {
        // The wording of dash.
        return match (meaning, verbose) {
            (Meaning::Alias(value), true) => format!("{word} is an alias for {value}"),
            (Meaning::Function(_), true) => format!("{word} is a shell function"),
            (Meaning::Builtin, true) if is_special(word, shell.state.dialect) => {
                format!("{word} is a special shell builtin")
            }
            _ => describe_bash(word, meaning, verbose),
        };
    }
    describe_bash(word, meaning, verbose)
}

/// Describes the meaning of the word in the format of Bash.
fn describe_bash(word: &str, meaning: &Meaning, verbose: bool) -> String {
    match (meaning, verbose) {
        (Meaning::Alias(value), true) => format!("{word} is aliased to `{value}'"),
        (Meaning::Alias(value), false) => format!("alias {word}='{value}'"),
        (Meaning::Keyword, true) => format!("{word} is a shell keyword"),
        (Meaning::Keyword, false) => word.to_owned(),
        (Meaning::Function(listing), true) => format!("{word} is a function\n{listing}"),
        (Meaning::Function(_), false) => word.to_owned(),
        (Meaning::Builtin, true) => format!("{word} is a shell builtin"),
        (Meaning::Builtin, false) => word.to_owned(),
        (Meaning::File(path), true) => format!("{word} is {path}"),
        (Meaning::File(path), false) => path.clone(),
    }
}

/// The builtin `command`.
pub(crate) fn command(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (flags, rest) = match parse_flags(args, "pvV") {
        Ok(parsed) => parsed,
        Err(letter) => return Ok(invalid_option(shell, name, letter)),
    };
    if shell.state.options.restricted && flags.contains(&'p') {
        shell.builtin_error(name, "-p: restricted");
        return Ok(1);
    }
    let verbose = flags.contains(&'V');
    if verbose || flags.contains(&'v') {
        let mut status = 0;
        // Dash looks up the first name only.
        let limit = if shell.state.dialect == Dialect::Sh {
            1
        } else {
            rest.len()
        };
        for word in rest.iter().take(limit) {
            let found = meanings(shell, word, false, false);
            match found.first() {
                Some(meaning) => {
                    shell.out(&format!("{}\n", describe(shell, word, meaning, verbose)))
                }
                None => {
                    if verbose {
                        shell.builtin_error(name, &format!("{word}: not found"));
                    }
                    status = if shell.state.dialect == Dialect::Bash {
                        1
                    } else {
                        127
                    };
                }
            }
        }
        return Ok(status);
    }
    if rest.is_empty() {
        return Ok(0);
    }
    if flags.contains(&'p') {
        let saved = shell.state.vars.snapshot("PATH");
        let default = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
        shell.state.vars.set_scalar("PATH", default.to_owned()).ok();
        let result = shell.dispatch(rest, &[], &[], false);
        shell.state.vars.restore("PATH", saved);
        return result;
    }
    shell.dispatch(rest, &[], &[], false)
}

/// The builtin `builtin`.
pub(crate) fn builtin(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let rest = if args.first().is_some_and(|a| a == "--") {
        args.get(1..).unwrap_or_default()
    } else {
        args
    };
    let Some(word) = rest.first() else {
        return Ok(0);
    };
    match lookup(word, shell.state.dialect) {
        Some(found) if !shell.disabled_builtins.contains(word.as_str()) => {
            super::invoke(&found, shell, word, rest.get(1..).unwrap_or_default())
        }
        _ => {
            shell.builtin_error(name, &format!("{word}: not a shell builtin"));
            Ok(1)
        }
    }
}

/// The builtin `type`.
pub(crate) fn type_command(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (flags, rest) = match parse_flags(args, "afptP") {
        Ok(parsed) => parsed,
        Err(letter) => return Ok(invalid_option(shell, name, letter)),
    };
    let all = flags.contains(&'a');
    let kind_only = flags.contains(&'t');
    let path_only = flags.contains(&'p') || flags.contains(&'P');
    let mut status = 0;
    for word in rest {
        let found = meanings(shell, word, all, path_only);
        if found.is_empty() {
            if !kind_only && !path_only {
                shell.builtin_error(name, &format!("{word}: not found"));
            }
            status = 1;
            continue;
        }
        let limit = if all { found.len() } else { 1 };
        for meaning in found.iter().take(limit) {
            if kind_only {
                let kind = match meaning {
                    Meaning::Alias(_) => "alias",
                    Meaning::Keyword => "keyword",
                    Meaning::Function(_) => "function",
                    Meaning::Builtin => "builtin",
                    Meaning::File(_) => "file",
                };
                shell.out(&format!("{kind}\n"));
            } else if path_only {
                if let Meaning::File(path) = meaning {
                    shell.out(&format!("{path}\n"));
                }
            } else {
                let text = describe(shell, word, meaning, true);
                shell.out(&format!("{text}\n"));
            }
        }
    }
    Ok(status)
}

/// The builtin `hash`.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Runs the hash builtin.
pub(crate) fn hash(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut clear = false;
    let mut delete = false;
    let mut listing = false;
    let mut show = false;
    let mut path: Option<String> = None;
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
        for letter in letters.chars() {
            match letter {
                'r' => clear = true,
                'd' => delete = true,
                'l' => listing = true,
                't' => show = true,
                'p' => {
                    index += 1;
                    match args.get(index) {
                        Some(value) => path = Some(value.clone()),
                        None => {
                            shell.builtin_error(name, "-p: option requires an argument");
                            return Ok(2);
                        }
                    }
                }
                other => return Ok(invalid_option(shell, name, other)),
            }
        }
        index += 1;
    }
    if shell.state.options.restricted
        && let Some(file) = &path
    {
        shell.builtin_error(name, &format!("{file}: restricted"));
        return Ok(1);
    }
    let names = args.get(index..).unwrap_or_default();
    if clear {
        shell.hashed.clear();
        return Ok(0);
    }
    if names.is_empty() {
        let bash = shell.state.dialect == Dialect::Bash;
        if shell.hashed.is_empty() {
            if !listing && bash {
                shell.out("hash: hash table empty\n");
            }
            return Ok(0);
        }
        let mut entries: Vec<(&String, &String)> = shell.hashed.iter().collect();
        entries.sort();
        if !listing && bash {
            shell.out("hits\tcommand\n");
        }
        for (word, location) in entries {
            if listing {
                shell.out(&format!("builtin hash -p {location} {word}\n"));
            } else if bash {
                shell.out(&format!("   1\t{location}\n"));
            } else {
                shell.out(&format!("{location}\n"));
            }
        }
        return Ok(0);
    }
    let mut status = 0;
    for word in names {
        if delete {
            if shell.hashed.remove(word).is_none() {
                shell.builtin_error(name, &format!("{word}: not found"));
                status = 1;
            }
        } else if show {
            match shell.hashed.get(word) {
                Some(location) => shell.out(&format!("{location}\n")),
                None => {
                    shell.builtin_error(name, &format!("{word}: not found"));
                    status = 1;
                }
            }
        } else if let Some(location) = &path {
            shell.hashed.insert(word.clone(), location.clone());
        } else {
            shell.hashed.remove(word);
            match shell.find_command(word, false) {
                Lookup::Found(location) => {
                    shell.hashed.insert(word.clone(), location);
                }
                _ => {
                    shell.builtin_error(name, &format!("{word}: not found"));
                    status = 1;
                }
            }
        }
    }
    Ok(status)
}

/// Returns the key of the trap for the specification.
fn trap_key(spec: &str) -> Option<TrapKey> {
    match spec {
        "EXIT" | "0" => Some(TrapKey::Exit),
        "ERR" => Some(TrapKey::Err),
        "DEBUG" => Some(TrapKey::Debug),
        "RETURN" => Some(TrapKey::Return),
        other => sys::signal_number(other)
            .filter(|n| *n > 0)
            .map(TrapKey::Signal),
    }
}

/// Returns the name of the trap.
fn trap_name(key: TrapKey) -> String {
    match key {
        TrapKey::Exit => "EXIT".to_owned(),
        TrapKey::Err => "ERR".to_owned(),
        TrapKey::Debug => "DEBUG".to_owned(),
        TrapKey::Return => "RETURN".to_owned(),
        TrapKey::Signal(number) => {
            format!("SIG{}", sys::signal_name(number).unwrap_or("UNKNOWN"))
        }
    }
}

/// Prints the traps.
fn print_traps(shell: &Shell, only: &[TrapKey]) {
    // A subshell reports the traps of its parent until it sets one itself.
    let listed = if shell.inherited_traps.is_empty() {
        &shell.traps
    } else {
        &shell.inherited_traps
    };
    for (key, command) in listed {
        if !only.is_empty() && !only.contains(key) {
            continue;
        }
        shell.out(&format!(
            "trap -- {} {}\n",
            quote_for_reuse(command),
            trap_name(*key)
        ));
    }
}

/// The builtin `trap`.
pub(crate) fn trap(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut rest = args;
    let mut print = false;
    if rest.first().is_some_and(|a| a == "-l") {
        shell.out(&signal_listing());
        return Ok(0);
    }
    if rest.first().is_some_and(|a| a == "-p") {
        print = true;
        rest = rest.get(1..).unwrap_or_default();
    }
    if rest.first().is_some_and(|a| a == "--") {
        rest = rest.get(1..).unwrap_or_default();
    }
    if rest.is_empty() || print {
        let mut keys = Vec::new();
        for spec in rest {
            match trap_key(spec) {
                Some(key) => keys.push(key),
                None => {
                    shell.builtin_error(name, &format!("{spec}: invalid signal specification"));
                    return Ok(1);
                }
            }
        }
        print_traps(shell, &keys);
        return Ok(0);
    }
    let Some((first, tail)) = rest.split_first() else {
        return Ok(0);
    };
    let (action, specs): (Option<&str>, &[String]) = if first == "-" {
        (None, tail)
    } else if rest.len() == 1 || first.parse::<u32>().is_ok() {
        (None, rest)
    } else {
        (Some(first.as_str()), tail)
    };
    let mut status = 0;
    shell.inherited_traps.clear();
    for spec in specs {
        let Some(key) = trap_key(spec) else {
            shell.builtin_error(name, &format!("{spec}: invalid signal specification"));
            status = 1;
            continue;
        };
        if let TrapKey::Signal(number) = key
            && (number == libc::SIGKILL || number == libc::SIGSTOP)
        {
            shell.builtin_error(name, &format!("{spec}: cannot trap this signal"));
            status = 1;
            continue;
        }
        match action {
            None => {
                shell.traps.remove(&key);
                if let TrapKey::Signal(number) = key {
                    sys::set_signal(number, Disposition::Default).ok();
                }
            }
            Some("") => {
                shell.traps.insert(key, String::new());
                if let TrapKey::Signal(number) = key {
                    sys::set_signal(number, Disposition::Ignore).ok();
                }
            }
            Some(text) => {
                shell.traps.insert(key, text.to_owned());
                if key == TrapKey::Return {
                    shell.return_trap_depth = Some(shell.frames.len());
                }
                if let TrapKey::Signal(number) = key {
                    sys::set_signal(number, Disposition::Catch).ok();
                }
            }
        }
    }
    Ok(status)
}

/// Applies the symbolic mode to the mask.
fn symbolic_mode(text: &str, current_mask: u32) -> Option<u32> {
    let mut permissions = !current_mask & 0o777;
    for clause in text.split(',') {
        let operator_at = clause.find(['+', '-', '='])?;
        let who: &str = &clause[..operator_at];
        let mut rest = &clause[operator_at..];
        let mut targets = 0_u32;
        for c in who.chars() {
            targets |= match c {
                'u' => 0o700,
                'g' => 0o070,
                'o' => 0o007,
                'a' => 0o777,
                _ => return None,
            };
        }
        if targets == 0 {
            targets = 0o777;
        }
        while let Some(operator) = rest.chars().next() {
            rest = &rest[1..];
            let end = rest.find(['+', '-', '=']).unwrap_or(rest.len());
            let (letters, tail) = rest.split_at(end);
            rest = tail;
            let mut bits = 0_u32;
            for c in letters.chars() {
                bits |= match c {
                    'r' => 0o444,
                    'w' => 0o222,
                    'x' | 'X' => 0o111,
                    'u' => spread((permissions >> 6) & 7),
                    'g' => spread((permissions >> 3) & 7),
                    'o' => spread(permissions & 7),
                    's' | 't' => 0,
                    _ => return None,
                };
            }
            let bits = bits & targets;
            match operator {
                '+' => permissions |= bits,
                '-' => permissions &= !bits,
                '=' => permissions = (permissions & !targets) | bits,
                _ => return None,
            }
        }
    }
    Some(!permissions & 0o777)
}

/// Copies the triple of the permissions to the three classes.
fn spread(triple: u32) -> u32 {
    (triple << 6) | (triple << 3) | triple
}

/// Describes the mask in the symbolic form.
fn describe_mask(mask: u32) -> String {
    let permissions = !mask & 0o777;
    let triple = |shift: u32| {
        let bits = (permissions >> shift) & 7;
        format!(
            "{}{}{}",
            if bits & 4 != 0 { "r" } else { "" },
            if bits & 2 != 0 { "w" } else { "" },
            if bits & 1 != 0 { "x" } else { "" }
        )
    };
    format!("u={},g={},o={}", triple(6), triple(3), triple(0))
}

/// Returns the message for a mode that `umask` cannot read.
fn umask_error(text: &str) -> String {
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_digit()) {
        return format!("{text}: octal number out of range");
    }
    let mut chars = text.chars().peekable();
    while chars
        .next_if(|c| matches!(c, 'u' | 'g' | 'o' | 'a'))
        .is_some()
    {}
    match chars.next() {
        Some('=' | '+' | '-') => {}
        other => {
            return format!(
                "`{}': invalid symbolic mode operator",
                other.unwrap_or('\0')
            );
        }
    }
    for c in chars {
        if !matches!(c, 'r' | 'w' | 'x' | 'X' | 's' | 't' | 'u' | 'g' | 'o' | ',') {
            return format!("`{c}': invalid symbolic mode character");
        }
    }
    format!("{text}: invalid mode")
}

/// The builtin `umask`.
pub(crate) fn umask(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (flags, rest) = match parse_flags(args, "pS") {
        Ok(parsed) => parsed,
        Err(letter) => return Ok(invalid_option(shell, name, letter)),
    };
    let current = sys::current_umask();
    let Some(text) = rest.first() else {
        if flags.contains(&'S') {
            shell.out(&format!("{}\n", describe_mask(current)));
        } else if flags.contains(&'p') {
            shell.out(&format!("umask {current:04o}\n"));
        } else {
            shell.out(&format!("{current:04o}\n"));
        }
        return Ok(0);
    };
    let mask = if text.chars().all(|c| c.is_digit(8)) && !text.is_empty() {
        u32::from_str_radix(text, 8).ok().filter(|m| *m <= 0o777)
    } else {
        symbolic_mode(text, current)
    };
    match mask {
        Some(mask) => {
            sys::umask(mask);
            Ok(0)
        }
        None => {
            shell.builtin_error(name, &umask_error(text));
            Ok(1)
        }
    }
}

/// Formats the resource limit.
fn format_limit(value: Option<u64>, scale: u64) -> String {
    value.map_or_else(
        || "unlimited".to_owned(),
        |v| (v / scale.max(1)).to_string(),
    )
}

/// Lays out a line of `ulimit -a`: the description on the left and the
/// unit with the option letter ending in column 40, at least two spaces apart.
fn limit_label(label: &str) -> String {
    match label.rfind(" (") {
        Some(split) => {
            let description = &label[..split];
            let unit = &label[split + 1..];
            let gap = 40_usize
                .saturating_sub(description.len() + unit.len())
                .max(2);
            format!("{description}{}{unit}", " ".repeat(gap))
        }
        None => label.to_owned(),
    }
}

/// The builtin `ulimit`.
pub(crate) fn ulimit(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut soft = false;
    let mut hard = false;
    let mut all = false;
    let mut resource = 'f';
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
        for letter in letters.chars() {
            match letter {
                'S' => soft = true,
                'H' => hard = true,
                'a' => all = true,
                other if sys::limit_info(other).is_some() => resource = other,
                other => return Ok(invalid_option(shell, name, other)),
            }
        }
        index += 1;
    }
    let value = args.get(index);
    if all {
        for letter in sys::LIMIT_LETTERS {
            if let (Some((scale, label)), Some(Ok(limit))) =
                (sys::limit_info(*letter), sys::get_limit(*letter))
            {
                let shown = if hard && !soft {
                    limit.hard
                } else {
                    limit.soft
                };
                shell.out(&format!(
                    "{} {}\n",
                    limit_label(label),
                    format_limit(shown, scale)
                ));
            }
            if *letter == 'n' {
                // The size of a pipe is not a resource limit.
                shell.out(&format!("{} 8\n", limit_label("pipe size (512 bytes, -p)")));
            }
        }
        return Ok(0);
    }
    let Some((scale, _)) = sys::limit_info(resource) else {
        return Ok(1);
    };
    let current = match sys::get_limit(resource) {
        Some(Ok(limit)) => limit,
        _ => {
            shell.builtin_error(name, "cannot get limit");
            return Ok(1);
        }
    };
    let Some(text) = value else {
        let shown = if hard && !soft {
            current.hard
        } else {
            current.soft
        };
        shell.out(&format!("{}\n", format_limit(shown, scale)));
        return Ok(0);
    };
    let wanted: Option<u64> = match text.as_str() {
        "unlimited" => None,
        "hard" => current.hard,
        "soft" => current.soft,
        number => match number.parse::<u64>() {
            Ok(n) => Some(n.saturating_mul(scale)),
            Err(_) => {
                shell.builtin_error(name, &format!("{number}: invalid number"));
                return Ok(1);
            }
        },
    };
    let mut updated = current;
    if hard || !soft {
        updated.hard = wanted;
    }
    if soft || !hard {
        updated.soft = wanted;
    }
    if let Some(Err(error)) = sys::set_limit(
        resource,
        Limit {
            soft: updated.soft,
            hard: updated.hard,
        },
    ) {
        shell.builtin_error(
            name,
            &format!("cannot modify limit: {}", os_message(&error)),
        );
        return Ok(1);
    }
    Ok(0)
}

/// Builds the line of the alias listing.
fn alias_line(bash: bool, word: &str, value: &str) -> String {
    let prefix = if bash { "alias " } else { "" };
    format!("{prefix}{word}='{}'", value.replace('\'', "'\\''"))
}

/// The builtin `alias`.
pub(crate) fn alias(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let rest = if args.first().is_some_and(|a| a == "-p") {
        args.get(1..).unwrap_or_default()
    } else {
        args
    };
    if rest.is_empty() {
        let mut entries: Vec<(&String, &String)> = shell.aliases.iter().collect();
        entries.sort();
        let bash = shell.state.dialect == Dialect::Bash;
        for (word, value) in entries {
            shell.out(&format!("{}\n", alias_line(bash, word, value)));
        }
        return Ok(0);
    }
    let mut status = 0;
    for argument in rest {
        match argument.split_once('=') {
            Some((word, value)) => {
                shell.aliases.insert(word.to_owned(), value.to_owned());
            }
            None => match shell.aliases.get(argument) {
                Some(value) => shell.out(&format!(
                    "{}\n",
                    alias_line(shell.state.dialect == Dialect::Bash, argument, value)
                )),
                None => {
                    shell.builtin_error(name, &format!("{argument}: not found"));
                    status = 1;
                }
            },
        }
    }
    Ok(status)
}

/// The builtin `unalias`.
pub(crate) fn unalias(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (flags, rest) = match parse_flags(args, "a") {
        Ok(parsed) => parsed,
        Err(letter) => return Ok(invalid_option(shell, name, letter)),
    };
    if flags.contains(&'a') {
        shell.aliases.clear();
        return Ok(0);
    }
    let mut status = 0;
    for word in rest {
        if shell.aliases.remove(word).is_none() {
            shell.builtin_error(name, &format!("{word}: not found"));
            status = 1;
        }
    }
    Ok(status)
}

/// The builtin `enable`.
pub(crate) fn enable(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    if shell.state.options.restricted && args.iter().any(|a| a == "-f" || a == "-d") {
        shell.builtin_error(name, "restricted");
        return Ok(1);
    }
    let (flags, rest) = match parse_flags(args, "adnps") {
        Ok(parsed) => parsed,
        Err(letter) => return Ok(invalid_option(shell, name, letter)),
    };
    let disable = flags.contains(&'n');
    if rest.is_empty() {
        let mut listed = names(shell.state.dialect);
        listed.sort_unstable();
        for builtin_name in listed {
            let disabled = shell.disabled_builtins.contains(builtin_name);
            if disable == disabled {
                let prefix = if disabled { "enable -n" } else { "enable" };
                shell.out(&format!("{prefix} {builtin_name}\n"));
            }
        }
        return Ok(0);
    }
    let mut status = 0;
    for word in rest {
        if lookup(word, shell.state.dialect).is_none() {
            shell.builtin_error(name, &format!("{word}: not a shell builtin"));
            status = 1;
        } else if disable {
            shell.disabled_builtins.insert(word.clone());
        } else {
            shell.disabled_builtins.remove(word);
        }
    }
    Ok(status)
}

/// The builtin `caller`.
pub(crate) fn caller(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let level = match args.first() {
        Some(text) => match text.parse::<usize>() {
            Ok(level) => level,
            Err(_) => {
                shell.builtin_error(name, &format!("{text}: invalid number"));
                return Ok(1);
            }
        },
        None => 0,
    };
    let frames = &shell.frames;
    if frames.is_empty() && level == 0 && !shell.source_names.is_empty() {
        // The main part of a script has no caller.
        shell.out("0 NULL\n");
        return Ok(0);
    }
    if level >= frames.len() {
        return Ok(1);
    }
    let Some(frame) = frames.get(frames.len() - 1 - level) else {
        return Ok(1);
    };
    let caller_name = if level + 1 < frames.len() {
        frames
            .get(frames.len() - 2 - level)
            .map_or_else(|| "main".to_owned(), |caller| caller.function.clone())
    } else {
        "main".to_owned()
    };
    let text = if args.is_empty() {
        format!("{} {}\n", frame.call_line, frame.source)
    } else {
        format!("{} {caller_name} {}\n", frame.call_line, frame.source)
    };
    shell.out(&text);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::{describe_mask, symbolic_mode, trap_key, trap_name};
    use crate::runtime::shell::TrapKey;

    /// Covers the case: parses trap specifications.
    #[test]
    fn parses_trap_specifications() {
        assert_eq!(trap_key("EXIT"), Some(TrapKey::Exit));
        assert_eq!(trap_key("0"), Some(TrapKey::Exit));
        assert_eq!(trap_key("INT"), Some(TrapKey::Signal(libc::SIGINT)));
        assert_eq!(trap_key("SIGTERM"), Some(TrapKey::Signal(libc::SIGTERM)));
        assert_eq!(trap_key("NOPE"), None);
        assert_eq!(trap_name(TrapKey::Signal(libc::SIGHUP)), "SIGHUP");
        assert_eq!(trap_name(TrapKey::Err), "ERR");
    }

    /// Covers the case: computes symbolic umask.
    #[test]
    fn computes_symbolic_umask() {
        assert_eq!(symbolic_mode("u=rwx,g=rx,o=rx", 0o077), Some(0o022));
        assert_eq!(symbolic_mode("go-w", 0o000), Some(0o022));
        assert_eq!(symbolic_mode("a=", 0o022), Some(0o777));
        assert_eq!(symbolic_mode("q=r", 0o022), None);
        assert_eq!(describe_mask(0o022), "u=rwx,g=rx,o=rx");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
