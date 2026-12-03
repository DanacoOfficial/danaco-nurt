// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::complete
// Responsibility:   The builtins `compgen`, `complete`, `compopt` and `bind`.
// Dependencies:     builtins, shell
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The builtins `compgen`, `complete`, `compopt` and `bind`.

use super::set::SHOPT_NAMES;
use super::{KEYWORDS, names};
use crate::flow::Flow;
use crate::pattern::Pattern;
use crate::runtime::shell::Shell;
use crate::runtime::sys;

/// The options of `compgen` and `complete` that take a value.
const VALUE_OPTIONS: &str = "AWGFCXPSoDEI";

/// The actions of the short options.
fn short_action(letter: char) -> Option<&'static str> {
    Some(match letter {
        'a' => "alias",
        'b' => "builtin",
        'c' => "command",
        'd' => "directory",
        'e' => "export",
        'f' => "file",
        'g' => "group",
        'j' => "job",
        'k' => "keyword",
        's' => "service",
        'u' => "user",
        'v' => "variable",
        _ => return None,
    })
}

#[derive(Default)]
struct Request {
    actions: Vec<String>,
    words: Option<String>,
    glob: Option<String>,
    filter: Option<String>,
    prefix: String,
    suffix: String,
    word: String,
}

fn parse_request(args: &[String]) -> Result<Request, String> {
    let mut request = Request::default();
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
        while position < chars.len() {
            let letter = chars[position];
            position += 1;
            if VALUE_OPTIONS.contains(letter) {
                let value = if position < chars.len() {
                    let rest: String = chars[position..].iter().collect();
                    position = chars.len();
                    rest
                } else {
                    index += 1;
                    args.get(index)
                        .cloned()
                        .ok_or_else(|| format!("-{letter}: option requires an argument"))?
                };
                match letter {
                    'A' => request.actions.push(value),
                    'W' => request.words = Some(value),
                    'G' => request.glob = Some(value),
                    'X' => request.filter = Some(value),
                    'P' => request.prefix = value,
                    'S' => request.suffix = value,
                    _ => {}
                }
            } else if let Some(action) = short_action(letter) {
                request.actions.push(action.to_owned());
            } else {
                return Err(format!("-{letter}: invalid option"));
            }
        }
        index += 1;
    }
    request.word = args.get(index).cloned().unwrap_or_default();
    Ok(request)
}

fn directory_entries(word: &str, directories_only: bool) -> Vec<String> {
    let (directory, prefix) = match word.rfind('/') {
        Some(slash) => (&word[..=slash], &word[slash + 1..]),
        None => ("", word),
    };
    let listing = if directory.is_empty() { "." } else { directory };
    let Ok(entries) = std::fs::read_dir(listing) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let entry_name = entry.file_name().to_string_lossy().into_owned();
        if !entry_name.starts_with(prefix)
            || (entry_name.starts_with('.') && !prefix.starts_with('.'))
        {
            continue;
        }
        if directories_only && !entry.path().is_dir() {
            continue;
        }
        found.push(format!("{directory}{entry_name}"));
    }
    found.sort();
    found
}

fn commands_in_path(shell: &Shell, prefix: &str) -> Vec<String> {
    let mut found = Vec::new();
    let search = shell.state.vars.get_scalar("PATH").unwrap_or_default();
    for directory in search.split(':') {
        let directory = if directory.is_empty() { "." } else { directory };
        let Ok(entries) = std::fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let entry_name = entry.file_name().to_string_lossy().into_owned();
            if entry_name.starts_with(prefix)
                && sys::access(&format!("{directory}/{entry_name}"), 1)
            {
                found.push(entry_name);
            }
        }
    }
    found
}

fn candidates(shell: &Shell, request: &Request) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    if let Some(list) = &request.words {
        found.extend(list.split_whitespace().map(str::to_owned));
    }
    for action in &request.actions {
        match action.as_str() {
            "alias" => found.extend(shell.aliases.keys().cloned()),
            "builtin" | "helptopic" => {
                found.extend(names(shell.state.dialect).into_iter().map(str::to_owned));
            }
            "command" => {
                found.extend(shell.aliases.keys().cloned());
                found.extend(shell.functions.keys().cloned());
                found.extend(names(shell.state.dialect).into_iter().map(str::to_owned));
                found.extend(KEYWORDS.iter().map(|k| (*k).to_owned()));
                found.extend(commands_in_path(shell, &request.word));
            }
            "directory" => found.extend(directory_entries(&request.word, true)),
            "file" => found.extend(directory_entries(&request.word, false)),
            "function" => found.extend(shell.functions.keys().cloned()),
            "keyword" => found.extend(KEYWORDS.iter().map(|k| (*k).to_owned())),
            "variable" | "arrayvar" => found.extend(shell.state.vars.names()),
            "export" => found.extend(shell.state.vars.exported().into_iter().map(|(n, _)| n)),
            "shopt" => found.extend(SHOPT_NAMES.iter().map(|n| (*n).to_owned())),
            "signal" => found.extend(sys::SIGNALS.iter().map(|(n, _)| format!("SIG{n}"))),
            "job" => found.extend(shell.jobs.all().iter().map(|job| job.command.clone())),
            "user" => {
                if let Ok(passwd) = std::fs::read_to_string("/etc/passwd") {
                    found.extend(
                        passwd
                            .lines()
                            .filter_map(|l| l.split(':').next().map(str::to_owned)),
                    );
                }
            }
            _ => {}
        }
    }
    if let Some(glob) = &request.glob {
        found.extend(crate::glob::expand(
            glob,
            &crate::glob::GlobOptions::default(),
        ));
    }
    found
}

/// Returns the words that the options of a `complete` specification offer,
/// for the completion in the interactive shell.
pub(crate) fn spec_words(shell: &Shell, options: &[String]) -> Vec<String> {
    let mut arguments: Vec<String> = options.to_vec();
    arguments.push("--".to_owned());
    match parse_request(&arguments) {
        Ok(request) => candidates(shell, &request),
        Err(_) => Vec::new(),
    }
}

/// The builtin `compgen`.
pub(crate) fn compgen(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let request = match parse_request(args) {
        Ok(request) => request,
        Err(message) => {
            shell.builtin_error(name, &message);
            return Ok(2);
        }
    };
    let mut found = candidates(shell, &request);
    found.retain(|candidate| candidate.starts_with(&request.word));
    if let Some(filter) = &request.filter {
        let (negate, pattern) = match filter.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, filter.as_str()),
        };
        let compiled = Pattern::parse(pattern, true, false);
        found.retain(|candidate| compiled.matches(candidate) == negate);
    }
    found.dedup();
    if found.is_empty() {
        return Ok(1);
    }
    for candidate in found {
        shell.out(&format!(
            "{}{candidate}{}\n",
            request.prefix, request.suffix
        ));
    }
    Ok(0)
}

/// The builtin `complete`.
pub(crate) fn complete(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut remove = false;
    let mut print = false;
    let mut options: Vec<String> = Vec::new();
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
        let first = letters.chars().next().unwrap_or('-');
        match first {
            'r' => remove = true,
            'p' => print = true,
            letter
                if VALUE_OPTIONS.contains(letter)
                    && letter != 'D'
                    && letter != 'E'
                    && letter != 'I' =>
            {
                options.push(argument.clone());
                if letters.len() == 1 {
                    index += 1;
                    match args.get(index) {
                        Some(value) => options.push(value.clone()),
                        None => {
                            shell.builtin_error(
                                name,
                                &format!("-{letter}: option requires an argument"),
                            );
                            return Ok(2);
                        }
                    }
                }
            }
            _ => options.push(argument.clone()),
        }
        index += 1;
    }
    let commands = &args[index..];
    if print || (commands.is_empty() && !remove) {
        let mut entries: Vec<(&String, &Vec<String>)> = shell.completions.iter().collect();
        entries.sort();
        for (command, spec) in entries {
            if !commands.is_empty() && !commands.contains(command) {
                continue;
            }
            shell.out(&format!("complete {} {command}\n", spec.join(" ")));
        }
        return Ok(0);
    }
    if remove {
        if commands.is_empty() {
            shell.completions.clear();
        }
        for command in commands {
            shell.completions.remove(command);
        }
        return Ok(0);
    }
    for command in commands {
        shell.completions.insert(command.clone(), options.clone());
    }
    Ok(0)
}

/// The builtin `compopt`.
pub(crate) fn compopt(_shell: &mut Shell, _name: &str, _args: &[String]) -> Flow<i32> {
    Ok(0)
}

/// The builtin `bind`.
pub(crate) fn bind(_shell: &mut Shell, _name: &str, _args: &[String]) -> Flow<i32> {
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::{parse_request, short_action};

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parses_compgen_options() {
        let request = parse_request(&strings(&[
            "-W",
            "alpha beta",
            "-P",
            "x",
            "-S",
            "y",
            "--",
            "al",
        ]))
        .unwrap();
        assert_eq!(request.words.as_deref(), Some("alpha beta"));
        assert_eq!(request.prefix, "x");
        assert_eq!(request.suffix, "y");
        assert_eq!(request.word, "al");
        let request = parse_request(&strings(&["-abc"])).unwrap();
        assert_eq!(request.actions, ["alias", "builtin", "command"]);
        assert!(parse_request(&strings(&["-Z"])).is_err());
        assert!(parse_request(&strings(&["-W"])).is_err());
        assert_eq!(short_action('v'), Some("variable"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
