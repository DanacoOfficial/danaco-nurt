// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::completion::engine
// Responsibility:   Completion of a line of the interactive shell: the words, the specification and the options.
// Dependencies:     generate, shell, spec
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Completion of a line of the interactive shell: it splits the line into the
//! words of `COMP_WORDS`, picks the specification, runs it and applies the
//! options that the specification sets.

use std::collections::BTreeMap;

use super::generate::{Invocation, file_matches, generate};
use super::spec::{CompSpec, DEFAULT_KEY, EMPTY_KEY, INITIAL_KEY, has_option};
use crate::runtime::builtins::{KEYWORDS, names};
use crate::runtime::shell::Shell;
use crate::vars::Value;

/// The default of `COMP_WORDBREAKS`.
const DEFAULT_WORD_BREAKS: &str = " \t\n\"'@><=;|&(:";

/// The characters at which the line editor starts a new word.
const READLINE_BREAKS: &str = " \t\n\"\\'`@$><=;|&{(";

/// The words that stand before a command and do not end the command position.
const COMMAND_PREFIXES: [&str; 12] = [
    "!", "time", "{", "if", "then", "else", "elif", "while", "until", "do", "&&", "||",
];

/// One word of a command line with its place in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Word {
    /// The text as typed, with the quotes.
    pub(crate) text: String,
    /// Byte offset of the first character.
    pub(crate) start: usize,
}

/// One word that the completion offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    /// The text that replaces the word being completed.
    pub(crate) value: String,
    /// Whether a space follows when this is the only word.
    pub(crate) append_space: bool,
}

/// The result of the completion of a line.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Completion {
    /// Byte offset at which the replaced text starts.
    pub(crate) start: usize,
    /// The words offered, in order.
    pub(crate) items: Vec<Item>,
}

/// Returns the byte offset at which the command that contains the end of
/// `prefix` starts: after the last `;`, `|`, `&`, `(`, back quote or line break
/// that is not quoted.
fn command_start(prefix: &str) -> usize {
    let mut start = 0;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, c) in prefix.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (c, quote) {
            ('\\', None | Some('"')) => escaped = true,
            ('\'' | '"', None) => quote = Some(c),
            ('\'', Some('\'')) | ('"', Some('"')) => quote = None,
            (';' | '|' | '&' | '(' | '`' | '\n', None) => start = index + c.len_utf8(),
            _ => {}
        }
    }
    start
}

/// Splits text into words as bash does for `COMP_WORDS`: at white space and at
/// the characters of `breaks`; a run of break characters is a word of its own.
pub(crate) fn split_words(text: &str, breaks: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut current: Option<Word> = None;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut in_breaks = false;
    for (index, c) in text.char_indices() {
        let plain = quote.is_none() && !escaped;
        if plain && c.is_whitespace() {
            words.extend(current.take());
            in_breaks = false;
            continue;
        }
        let is_break =
            plain && breaks.contains(c) && !c.is_whitespace() && !matches!(c, '\'' | '"');
        if is_break != in_breaks {
            words.extend(current.take());
            in_breaks = is_break;
        }
        let word = current.get_or_insert_with(|| Word {
            text: String::new(),
            start: index,
        });
        word.text.push(c);
        if escaped {
            escaped = false;
            continue;
        }
        match (c, quote) {
            ('\\', None | Some('"')) => escaped = true,
            ('\'' | '"', None) => quote = Some(c),
            ('\'', Some('\'')) | ('"', Some('"')) => quote = None,
            _ => {}
        }
    }
    words.extend(current.take());
    words
}

/// Returns the offset at which the word that the line editor completes starts.
fn text_start(prefix: &str) -> usize {
    prefix
        .rfind(|c: char| READLINE_BREAKS.contains(c))
        .map_or(0, |index| {
            index + prefix[index..].chars().next().map_or(1, char::len_utf8)
        })
}

/// Escapes the characters of a file name that the shell would read in another
/// way.
fn quote_filename(text: &str) -> String {
    let mut quoted = String::new();
    for c in text.chars() {
        if " \t\n\\\"'@<>=;|&()#$`?*[!:{".contains(c) {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted
}

/// Returns the commands that a word at the command position can complete to.
fn command_words(shell: &Shell, word: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    found.extend(shell.aliases.keys().cloned());
    found.extend(KEYWORDS.iter().map(|keyword| (*keyword).to_owned()));
    found.extend(shell.functions.keys().cloned());
    found.extend(names(shell.state.dialect).into_iter().map(str::to_owned));
    let search = shell.state.vars.get_scalar("PATH").unwrap_or_default();
    for directory in search.split(':') {
        let directory = if directory.is_empty() { "." } else { directory };
        if let Ok(entries) = std::fs::read_dir(directory) {
            found.extend(
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.file_name().to_string_lossy().into_owned()),
            );
        }
    }
    found.retain(|candidate| candidate.starts_with(word));
    found
}

/// Returns the default completion of the line editor for `text`.
fn default_words(shell: &Shell, text: &str, command_position: bool) -> (Vec<String>, bool) {
    if let Some(name) = text.strip_prefix("${") {
        let found = shell
            .state
            .vars
            .names()
            .into_iter()
            .filter(|variable| variable.starts_with(name))
            .map(|variable| format!("${{{variable}}}"))
            .collect();
        return (found, false);
    }
    if let Some(name) = text.strip_prefix('$') {
        let found = shell
            .state
            .vars
            .names()
            .into_iter()
            .filter(|variable| variable.starts_with(name))
            .map(|variable| format!("${variable}"))
            .collect();
        return (found, false);
    }
    if let Some(name) = text.strip_prefix('~')
        && !name.contains('/')
    {
        let found = std::fs::read_to_string("/etc/passwd")
            .map(|passwd| {
                passwd
                    .lines()
                    .filter_map(|line| line.split(':').next())
                    .filter(|user| user.starts_with(name))
                    .map(|user| format!("~{user}"))
                    .collect()
            })
            .unwrap_or_default();
        return (found, false);
    }
    if command_position && !text.contains('/') {
        return (command_words(shell, text), false);
    }
    (file_matches(shell, text, false), true)
}

/// Looks up the specification for a command: by the whole name, then by the
/// name of the file.
fn lookup(shell: &Shell, command: &str) -> Option<CompSpec> {
    shell.completions.get(command).cloned().or_else(|| {
        command
            .rsplit('/')
            .next()
            .filter(|base| *base != command)
            .and_then(|base| shell.completions.get(base).cloned())
    })
}

/// Sets the variables that a completion function reads.
fn set_variables(shell: &mut Shell, line: &str, point: usize, words: &[String], cword: usize) {
    let vars = &mut shell.state.vars;
    let indexed: BTreeMap<i64, String> = words
        .iter()
        .enumerate()
        .map(|(index, word)| (i64::try_from(index).unwrap_or(0), word.clone()))
        .collect();
    vars.set_value("COMP_WORDS", Value::Indexed(indexed)).ok();
    vars.set_scalar("COMP_CWORD", cword.to_string()).ok();
    vars.set_scalar("COMP_LINE", line.to_owned()).ok();
    vars.set_scalar("COMP_POINT", point.to_string()).ok();
    vars.set_scalar("COMP_KEY", "9".to_owned()).ok();
    vars.set_scalar("COMP_TYPE", "9".to_owned()).ok();
}

/// Removes the variables that [`set_variables`] set.
fn clear_variables(shell: &mut Shell) {
    for name in [
        "COMP_WORDS",
        "COMP_CWORD",
        "COMP_LINE",
        "COMP_POINT",
        "COMP_KEY",
        "COMP_TYPE",
    ] {
        shell.state.vars.unset(name).ok();
    }
}

/// Completes the line `line` with the cursor at byte offset `point`.
pub(crate) fn complete_line(shell: &mut Shell, line: &str, point: usize) -> Completion {
    let point = point.min(line.len());
    let prefix = &line[..point];
    let segment = command_start(prefix);
    let breaks = shell
        .state
        .vars
        .get_scalar("COMP_WORDBREAKS")
        .unwrap_or_else(|| DEFAULT_WORD_BREAKS.to_owned());
    let mut words = split_words(&prefix[segment..], &breaks);
    let new_word = prefix[segment..]
        .chars()
        .last()
        .is_none_or(|c| c.is_whitespace())
        && !prefix[segment..].ends_with("\\ ");
    if new_word {
        words.push(Word {
            text: String::new(),
            start: prefix.len() - segment,
        });
    }
    let mut skipped = 0;
    while skipped + 1 < words.len()
        && words.get(skipped).is_some_and(|word| {
            COMMAND_PREFIXES.contains(&word.text.as_str()) || is_assignment(&word.text)
        })
    {
        skipped += 1;
    }
    let words = words.get(skipped..).unwrap_or_default();
    let segment = segment + words.first().map_or(0, |word| word.start);
    let words_text: Vec<String> = words.iter().map(|word| word.text.clone()).collect();
    let cword = words_text.len().saturating_sub(1);
    let text_from = if new_word {
        prefix.len()
    } else {
        text_start(prefix).max(segment)
    };
    let text = prefix[text_from..].to_owned();
    let command_position = cword == 0;
    let command = words_text.first().cloned().unwrap_or_default();
    let empty_line = command_position && text.is_empty();
    let key = if empty_line {
        EMPTY_KEY
    } else if command_position {
        INITIAL_KEY
    } else {
        ""
    };
    let spec = if command_position {
        shell.completions.get(key).cloned()
    } else {
        lookup(shell, &command).or_else(|| shell.completions.get(DEFAULT_KEY).cloned())
    };
    let previous = cword
        .checked_sub(1)
        .and_then(|index| words_text.get(index))
        .cloned()
        .unwrap_or_default();
    let line_text = &line[segment..];
    set_variables(shell, line_text, point - segment, &words_text, cword);
    let mut options = 0;
    let mut found: Vec<String> = Vec::new();
    let mut used_spec = false;
    if let Some(mut spec) = spec {
        used_spec = true;
        let mut attempts = 0;
        loop {
            shell.completion_options = Some(spec.options);
            let call = Invocation {
                command: &command,
                word: &text,
                previous: &previous,
            };
            let generated = generate(shell, &spec, &call);
            options = shell.completion_options.take().unwrap_or(spec.options);
            let Ok(generated) = generated else {
                break;
            };
            found = generated.words;
            attempts += 1;
            if generated.retry && attempts < 2 {
                let reloaded = if command_position {
                    shell.completions.get(key).cloned()
                } else {
                    lookup(shell, &command).or_else(|| shell.completions.get(DEFAULT_KEY).cloned())
                };
                if let Some(next) = reloaded {
                    spec = next;
                    continue;
                }
            }
            break;
        }
    }
    clear_variables(shell);
    let mut file_words = false;
    if found.is_empty()
        && (!used_spec || has_option(options, "default") || has_option(options, "bashdefault"))
    {
        let (defaults, files) = default_words(shell, &text, command_position);
        found = defaults;
        file_words = files;
    }
    if has_option(options, "filenames") || file_words {
        file_words = true;
    }
    if !has_option(options, "nosort") {
        found.sort();
    }
    found.dedup();
    let nospace = has_option(options, "nospace");
    let quote = !has_option(options, "noquote");
    let items = found
        .into_iter()
        .map(|candidate| {
            let is_dir = file_words && is_directory(shell, &candidate);
            let mut value = if file_words && quote {
                quote_filename(&candidate)
            } else {
                candidate.clone()
            };
            if is_dir && !value.ends_with('/') {
                value.push('/');
            }
            Item {
                value,
                append_space: !nospace && !is_dir,
            }
        })
        .collect();
    Completion {
        start: text_from,
        items,
    }
}

/// Returns whether `name` is a directory; a leading `~/` stands for `HOME`.
fn is_directory(shell: &Shell, name: &str) -> bool {
    let path = match name.strip_prefix("~/") {
        Some(rest) => format!(
            "{}/{rest}",
            shell.state.vars.get_scalar("HOME").unwrap_or_default()
        ),
        None => name.to_owned(),
    };
    std::path::Path::new(&path).is_dir()
}

/// Returns whether `word` is an assignment such as `name=value`.
fn is_assignment(word: &str) -> bool {
    word.find('=').is_some_and(|index| {
        index > 0 && crate::vars::is_valid_name(word[..index].trim_end_matches('+'))
    })
}

#[cfg(test)]
mod tests {
    use super::{command_start, split_words};

    /// Covers the case: finds the start of the command.
    #[test]
    fn finds_the_start_of_the_command() {
        assert_eq!(command_start("echo a; ls -l"), 7);
        assert_eq!(command_start("echo 'a;b' c"), 0);
        assert_eq!(command_start("a | b"), 3);
    }

    /// Covers the case: splits words at the break characters.
    #[test]
    fn splits_words_at_the_break_characters() {
        let words: Vec<String> = split_words("cmd --opt=val 'a b'", " \t\n\"'@><=;|&(:")
            .into_iter()
            .map(|word| word.text)
            .collect();
        assert_eq!(words, ["cmd", "--opt", "=", "val", "'a b'"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
