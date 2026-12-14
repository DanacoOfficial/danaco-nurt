// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::shellrc
// Responsibility:   Translation of the statements that configure an interactive shell (aliases, prompt, key bindings, edit mode, history, completion) into the words of the Danaco Nurt shell.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of the statements that configure an interactive shell.
//!
//! A `.bashrc` or a PowerShell profile holds, besides commands, statements
//! that configure the session: aliases, the prompt, key bindings, the edit
//! mode, the history and the completion of arguments. `nurt` has a word of the
//! shell for each of them (`alias`, `unalias`, `prompt`, `bind`, `edit_mode`,
//! `shell_history`, `fc`, `source`, `complete`). This module translates the
//! habit into that word, as plain text, so that `source ~/.bashrc` in a
//! session and `nurt migrate` of a profile keep what the account configured.
//!
//! | Rule | Bash | PowerShell | Result |
//! |---|---|---|---|
//! | `S01` | `alias ll='ls -l'` | | `alias ll = "ls -l"` |
//! | `S02` | `unalias ll`, `unalias -a` | | `unalias ll`, `unalias -a` |
//! | `S03` | `source f`, `. f` | | `source "f"` |
//! | `S04` | `PS1='\u@\h:\w\$ '` | | `prompt "{user}@{host}:{dir}{sigil} "` |
//! | `S05` | `bind '"\C-x": clear-screen'` | | `bind "ctrl-x" clear-screen` |
//! | `S06` | `set -o vi`, `set -o emacs` | | `edit_mode vi`, `edit_mode emacs` |
//! | `S07` | `history 20` | | `shell_history 20` |
//! | `S08` | `fc -ln -5` | | `fc -l -n -5` |
//! | `S09` | `complete -W 'a b' cmd` | | `complete cmd words: "a b"` |
//! | `S10` | `compgen -W 'a b' -- x` | | `complete list words: "a b" prefix: "x"` |
//! | `S11` | | `Set-Alias ll Get-ChildItem` | `alias ll = "Get-ChildItem"` |
//! | `S12` | | `Set-PSReadLineOption -EditMode Vi` | `edit_mode vi` |
//! | `S13` | | `Set-PSReadLineKeyHandler -Key Ctrl+x -Function ClearScreen` | `bind "ctrl-x" clear-screen` |
//! | `S14` | | `function prompt { "PS $PWD> " }` | `prompt "PS {dir}> "` |
//!
//! A statement that has no word of the shell (a shell function as a
//! completion handler, a script block as a key handler, a prompt that runs
//! commands) is not translated; [`translate_rc`] lists it as skipped.
//!
//! # Examples
//!
//! ```
//! use nurt_correct::shellrc::translate_bash;
//!
//! let statement = translate_bash("alias ll='ls -l'").expect("an alias");
//! assert_eq!(statement.text, "alias ll = \"ls -l\"");
//! assert_eq!(statement.rule, "S01");
//! assert!(translate_bash("ls -l").is_none());
//! ```

use std::collections::BTreeMap;

/// The shell language of the text that is translated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// Bash or another POSIX shell.
    Bash,
    /// PowerShell.
    PowerShell,
}

/// A translated statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionStatement {
    /// The statement in the words of the Nurt shell; several statements are
    /// separated by line breaks.
    pub text: String,
    /// The rule that translated it, `S01` to `S14`.
    pub rule: &'static str,
}

/// A statement of a file that was not translated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// Line of the file on which the statement starts, from 1.
    pub line: usize,
    /// The statement as written.
    pub text: String,
}

/// Translation of a whole file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RcTranslation {
    /// The translated statements, in the order of the file.
    pub statements: Vec<String>,
    /// The statements without a translation.
    pub skipped: Vec<Skipped>,
}

/// A word of a statement of the shell with the quotes removed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Word {
    text: String,
    raw: String,
}

/// The characters of a statement, read one by one.
type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

/// Reads a single-quoted text after its opening quote into `word`. `None`
/// when the quote is not closed.
fn read_single_quoted(chars: &mut Chars<'_>, word: &mut Word) -> Option<()> {
    loop {
        let next = chars.next()?;
        word.raw.push(next);
        if next == '\'' {
            return Some(());
        }
        word.text.push(next);
    }
}

/// Reads a double-quoted text after its opening quote into `word`; `\"` and
/// `\\` lose the backslash, any other escape keeps it. `None` when the quote
/// is not closed.
fn read_double_quoted(chars: &mut Chars<'_>, word: &mut Word) -> Option<()> {
    loop {
        let next = chars.next()?;
        word.raw.push(next);
        match next {
            '"' => return Some(()),
            '\\' => {
                let escaped = chars.next()?;
                word.raw.push(escaped);
                if !matches!(escaped, '"' | '\\') {
                    word.text.push('\\');
                }
                word.text.push(escaped);
            }
            other => word.text.push(other),
        }
    }
}

/// Reads one character of a word, quotes and escapes included, into `word`.
/// `None` when a quote or an escape is not finished.
fn read_word_character(ch: char, chars: &mut Chars<'_>, word: &mut Word) -> Option<()> {
    word.raw.push(ch);
    match ch {
        '\'' => read_single_quoted(chars, word),
        '"' => read_double_quoted(chars, word),
        '\\' => {
            let escaped = chars.next()?;
            word.raw.push(escaped);
            word.text.push(escaped);
            Some(())
        }
        other => {
            word.text.push(other);
            Some(())
        }
    }
}

/// Splits a simple statement into words. Quotes and backslashes are removed
/// from `text`; `raw` keeps the word as written. A statement with a list
/// operator, a pipe, a redirection or an unfinished quote is not simple.
fn split_words(line: &str) -> Option<Vec<Word>> {
    let mut words = Vec::new();
    let mut current: Option<Word> = None;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            ' ' | '\t' => words.extend(current.take()),
            '#' if current.is_none() => break,
            ';' | '|' | '&' | '<' | '>' | '\n' => return None,
            other => {
                let word = current.get_or_insert_with(|| Word {
                    text: String::new(),
                    raw: String::new(),
                });
                read_word_character(other, &mut chars, word)?;
            }
        }
    }
    words.extend(current);
    (!words.is_empty()).then_some(words)
}

/// Whether `text` holds a parameter expansion or a substitution.
fn expands(text: &str) -> bool {
    text.contains(['$', '`'])
}

/// Writes `text` as a double-quoted text of the language.
fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for ch in text.chars() {
        match ch {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\t' => quoted.push_str("\\t"),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// Builds a statement of the session with the rule.
fn statement(text: String, rule: &'static str) -> Option<SessionStatement> {
    Some(SessionStatement { text, rule })
}

/// Translates a statement written for bash. Returns `None` when the line is
/// not a statement that configures the session or has no translation.
#[must_use]
pub fn translate_bash(line: &str) -> Option<SessionStatement> {
    let words = split_words(line.trim())?;
    let (first, rest) = words.split_first()?;
    let rest_text: Vec<&str> = rest.iter().map(|word| word.text.as_str()).collect();
    match first.text.as_str() {
        "alias" => bash_alias(rest),
        "unalias" => bash_unalias(&rest_text),
        "source" | "." => bash_source(rest),
        "export" | "declare" | "typeset" | "readonly" => bash_prompt_assignment(rest),
        "set" => bash_set(&rest_text),
        "history" => bash_history(&rest_text),
        "fc" => bash_fc(&rest_text),
        "bind" => bash_bind(&rest_text),
        "complete" => bash_complete(&rest_text),
        "compgen" => bash_compgen(&rest_text),
        name if name.starts_with("PS1=") => ps1_statement(first.raw.get("PS1=".len()..)?),
        _ => None,
    }
}

/// Translates the bash alias command.
fn bash_alias(rest: &[Word]) -> Option<SessionStatement> {
    let mut lines = Vec::new();
    for word in rest {
        if word.text.starts_with('-') {
            continue;
        }
        let Some((name, value)) = word.text.split_once('=') else {
            lines.push(format!("alias {}", word.text));
            continue;
        };
        if name.is_empty() || value.is_empty() {
            return None;
        }
        lines.push(format!("alias {name} = {}", quote(value)));
    }
    if lines.is_empty() {
        lines.push("alias".to_owned());
    }
    statement(lines.join("\n"), "S01")
}

/// Translates the bash unalias command.
fn bash_unalias(rest: &[&str]) -> Option<SessionStatement> {
    if rest.is_empty() {
        return None;
    }
    statement(format!("unalias {}", rest.join(" ")), "S02")
}

/// Translates the bash source command.
fn bash_source(rest: &[Word]) -> Option<SessionStatement> {
    let [file] = rest else {
        return None;
    };
    if expands(&file.text) && !file.text.starts_with("$HOME/") {
        return None;
    }
    let path = match file.text.strip_prefix("$HOME/") {
        Some(tail) => format!("~/{tail}"),
        None => file.text.clone(),
    };
    statement(format!("source {}", quote(&path)), "S03")
}

/// Translates the assignment of a bash prompt.
fn bash_prompt_assignment(rest: &[Word]) -> Option<SessionStatement> {
    let assignment = rest.iter().find(|word| word.raw.starts_with("PS1="))?;
    ps1_statement(assignment.raw.get("PS1=".len()..)?)
}

/// Translates the bash set command.
fn bash_set(rest: &[&str]) -> Option<SessionStatement> {
    match rest {
        ["-o", "vi" | "vim"] => statement("edit_mode vi".to_owned(), "S06"),
        ["-o", "emacs"] | ["+o", "vi" | "vim"] => statement("edit_mode emacs".to_owned(), "S06"),
        _ => None,
    }
}

/// Translates the bash history command.
fn bash_history(rest: &[&str]) -> Option<SessionStatement> {
    match rest {
        [] => statement("shell_history".to_owned(), "S07"),
        [count] if count.parse::<usize>().is_ok() => {
            statement(format!("shell_history {count}"), "S07")
        }
        _ => None,
    }
}

/// Translates the bash fc command.
fn bash_fc(rest: &[&str]) -> Option<SessionStatement> {
    let mut words = vec!["fc".to_owned()];
    let mut editor_next = false;
    for word in rest {
        if editor_next {
            words.push((*word).to_owned());
            editor_next = false;
        } else if *word == "-e" {
            words.push("-e".to_owned());
            editor_next = true;
        } else if let Some(group) = word.strip_prefix('-').filter(|group| {
            !group.is_empty()
                && group
                    .chars()
                    .all(|letter| matches!(letter, 'l' | 'n' | 'r' | 's'))
        }) {
            words.extend(group.chars().map(|letter| format!("-{letter}")));
        } else {
            words.push((*word).to_owned());
        }
    }
    statement(words.join(" "), "S08")
}

/// The functions of readline and the actions of the shell that stand for
/// them.
const READLINE_ACTIONS: &[(&str, &str)] = &[
    ("accept-line", "accept"),
    ("clear-screen", "clear-screen"),
    ("kill-line", "kill-line"),
    ("backward-kill-line", "kill-line-start"),
    ("unix-line-discard", "kill-line-start"),
    ("backward-kill-word", "kill-word-left"),
    ("unix-word-rubout", "kill-word-left"),
    ("kill-word", "kill-word-right"),
    ("backward-word", "word-left"),
    ("forward-word", "word-right"),
    ("backward-char", "left"),
    ("forward-char", "right"),
    ("beginning-of-line", "line-start"),
    ("end-of-line", "line-end"),
    ("reverse-search-history", "history-search"),
    ("history-search-backward", "history-search"),
    ("previous-history", "history-previous"),
    ("next-history", "history-next"),
    ("yank", "yank"),
    ("undo", "undo"),
    ("complete", "complete"),
    ("menu-complete", "complete"),
];

/// The action of the shell for a function of readline.
fn readline_action(function: &str) -> Option<&'static str> {
    READLINE_ACTIONS
        .iter()
        .find(|(name, _)| *name == function)
        .map(|(_, action)| *action)
}

/// The key of the shell for a readline key sequence: `\C-x`, `\M-x` or `\ex`.
fn readline_key(sequence: &str) -> Option<String> {
    if let Some(letter) = sequence.strip_prefix("\\C-") {
        return single_character(letter)
            .map(|letter| format!("ctrl-{}", letter.to_ascii_lowercase()));
    }
    for prefix in ["\\M-", "\\e"] {
        if let Some(letter) = sequence.strip_prefix(prefix) {
            return single_character(letter).map(|letter| format!("alt-{letter}"));
        }
    }
    match sequence {
        "\\t" => Some("tab".to_owned()),
        other => single_character(other).map(String::from),
    }
}

/// Returns the single character of the text, if it has one.
fn single_character(text: &str) -> Option<char> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(only), None) if !only.is_control() && only != '\\' => Some(only),
        _ => None,
    }
}

/// Translates the bash bind command.
fn bash_bind(rest: &[&str]) -> Option<SessionStatement> {
    let (normal, rest) = match rest {
        ["-m", keymap, tail @ ..] => (matches!(*keymap, "vi-command" | "vi-move"), tail),
        other => (false, other),
    };
    let [binding] = rest else {
        return None;
    };
    if let Some(mode) = binding.strip_prefix("set editing-mode ") {
        return match mode.trim() {
            "vi" => statement("edit_mode vi".to_owned(), "S05"),
            "emacs" => statement("edit_mode emacs".to_owned(), "S05"),
            _ => None,
        };
    }
    let (sequence, action) = binding.split_once(':')?;
    let sequence = sequence.trim();
    let sequence = sequence
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(sequence);
    let key = readline_key(sequence)?;
    let action = action.trim();
    let written = match action
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
    {
        Some(macro_text) => format!("insert {}", quote(macro_text)),
        None => readline_action(action)?.to_owned(),
    };
    let state = if normal { "normal " } else { "" };
    statement(format!("bind {state}{} {written}", quote(&key)), "S05")
}

/// The flags of `complete` and `compgen` that name a source of arguments.
const COMPLETION_FLAGS: &[(&str, &str)] = &[
    ("-f", "files"),
    ("-d", "directories"),
    ("-c", "commands"),
    ("-v", "variables"),
];

/// The actions of `complete -A` that name a source of arguments.
const COMPLETION_ACTIONS: &[(&str, &str)] = &[
    ("file", "files"),
    ("directory", "directories"),
    ("command", "commands"),
    ("variable", "variables"),
    ("hostname", "ssh-hosts"),
];

/// The source of arguments for an action of `complete -A` and the flags
/// `-f`, `-d`, `-c`, `-v`.
fn completion_source(flag: &str, action: Option<&str>) -> Option<&'static str> {
    let (table, key) = if flag == "-A" {
        (COMPLETION_ACTIONS, action?)
    } else {
        (COMPLETION_FLAGS, flag)
    };
    table
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, source)| *source)
}

/// What the flags of `complete` and `compgen` ask for.
#[derive(Debug, Default)]
struct CompletionFlags<'a> {
    words: Option<&'a str>,
    sources: Vec<&'static str>,
    operands: Vec<&'a str>,
}

/// Parses the flags of the completion command.
fn completion_flags<'a>(rest: &[&'a str]) -> Option<CompletionFlags<'a>> {
    let mut flags = CompletionFlags::default();
    let mut index = 0;
    while let Some(word) = rest.get(index) {
        index += 1;
        match *word {
            "-W" => flags.words = Some(*rest.get(index)?),
            "-o" | "-P" | "-S" | "-X" | "-G" => {}
            "-F" | "-C" => return None,
            "-A" => {
                let action = rest.get(index).copied();
                flags.sources.push(completion_source("-A", action)?);
            }
            "--" => {
                flags
                    .operands
                    .extend(rest.get(index..).unwrap_or_default().iter().copied());
                break;
            }
            flag @ ("-f" | "-d" | "-c" | "-v") => {
                flags.sources.extend(completion_source(flag, None))
            }
            other if other.starts_with('-') && other.len() > 1 => return None,
            other => flags.operands.push(other),
        }
        if matches!(*word, "-W" | "-o" | "-P" | "-S" | "-X" | "-G" | "-A") {
            index += 1;
        }
    }
    Some(flags)
}

/// Translates the bash complete command.
fn bash_complete(rest: &[&str]) -> Option<SessionStatement> {
    let flags = completion_flags(rest)?;
    if flags.operands.is_empty() || (flags.words.is_none() && flags.sources.is_empty()) {
        return None;
    }
    let mut lines = Vec::new();
    for command in &flags.operands {
        let mut line = format!("complete {command}");
        if let Some(words) = flags.words {
            line.push_str(&format!(" words: {}", quote(words)));
        }
        for source in &flags.sources {
            line.push_str(&format!(" args: {source}"));
        }
        lines.push(line);
    }
    statement(lines.join("\n"), "S09")
}

/// Translates the bash compgen command.
fn bash_compgen(rest: &[&str]) -> Option<SessionStatement> {
    let flags = completion_flags(rest)?;
    if flags.words.is_none() && flags.sources.is_empty() {
        return None;
    }
    let mut line = String::from("complete list");
    if let Some(words) = flags.words {
        line.push_str(&format!(" words: {}", quote(words)));
    }
    for source in &flags.sources {
        line.push_str(&format!(" args: {source}"));
    }
    if let Some(prefix) = flags.operands.last() {
        line.push_str(&format!(" prefix: {}", quote(prefix)));
    }
    statement(line, "S10")
}

/// The codes of `SGR` that the shell has a placeholder for.
const SGR_PLACEHOLDERS: &[(u32, &str)] = &[
    (0, "{reset}"),
    (39, "{reset}"),
    (1, "{bold}"),
    (2, "{dim}"),
    (30, "{black}"),
    (31, "{red}"),
    (32, "{green}"),
    (33, "{yellow}"),
    (34, "{blue}"),
    (35, "{magenta}"),
    (36, "{cyan}"),
    (37, "{white}"),
    (90, "{gray}"),
];

/// The name of a colour or a weight for a code of `SGR`.
fn sgr_placeholder(code: u32) -> Option<&'static str> {
    SGR_PLACEHOLDERS
        .iter()
        .find(|(known, _)| *known == code)
        .map(|(_, placeholder)| *placeholder)
}

/// Reads the rest of an escape sequence `[…m` after an ESC and returns the
/// placeholders of its codes.
fn read_sgr(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    if chars.peek() != Some(&'[') {
        return String::new();
    }
    chars.next();
    let mut parameters = String::new();
    let mut last = ' ';
    for next in chars.by_ref() {
        last = next;
        if next.is_ascii_alphabetic() {
            break;
        }
        parameters.push(next);
    }
    if last != 'm' {
        return String::new();
    }
    let codes: Vec<u32> = parameters
        .split(';')
        .map(|part| part.parse().unwrap_or(0))
        .collect();
    let mut written = String::new();
    let mut index = 0;
    while let Some(code) = codes.get(index) {
        index += 1;
        match code {
            38 | 48 => {
                index += if codes.get(index) == Some(&5) { 2 } else { 4 };
            }
            other => {
                if let Some(placeholder) = sgr_placeholder(*other) {
                    written.push_str(placeholder);
                }
            }
        }
    }
    written
}

/// The balanced text of a `$(…)` after its opening parenthesis.
fn read_substitution(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut depth = 1;
    let mut body = String::new();
    for next in chars.by_ref() {
        match next {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        body.push(next);
    }
    body
}

/// The placeholder for a substitution of the prompt: the branch for
/// `__git_ps1`, nothing for any other command.
fn substitution_placeholder(body: &str) -> String {
    if !body.contains("__git_ps1") {
        return String::new();
    }
    let format = body
        .split_once("__git_ps1")
        .map(|(_, tail)| tail.trim().trim_matches(|ch| ch == '"' || ch == '\''))
        .filter(|format| format.contains("%s") && !format.contains(['{', '}']))
        .map_or_else(|| " (%s)".to_owned(), str::to_owned);
    format!("{{git:{}}}", format.replace("%s", "|"))
}

/// The escapes of `PS1` that stand for a placeholder of the prompt.
const PS1_ESCAPES: &[(char, &str)] = &[
    ('u', "{user}"),
    ('h', "{host}"),
    ('H', "{host}"),
    ('w', "{dir}"),
    ('W', "{dirname}"),
    ('$', "{sigil}"),
    ('t', "{time}"),
    ('T', "{time}"),
    ('@', "{time}"),
    ('A', "{time}"),
    ('j', "{jobs}"),
    ('n', "{nl}"),
];

/// The escapes of `PS1` that have no counterpart and are left out.
const PS1_DROPPED: &str = "[]!#dsvVlar";

/// Writes the counterpart of the escape `\<escape>` of `PS1` to `format`.
/// An ESC written as `\e`, `\033` or `\x1b` is followed by its colour code.
fn ps1_escape(
    escape: Option<char>,
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    format: &mut String,
) {
    let Some(escape) = escape else {
        return;
    };
    if let Some((_, placeholder)) = PS1_ESCAPES.iter().find(|(known, _)| *known == escape) {
        format.push_str(placeholder);
        return;
    }
    match escape {
        'e' => format.push_str(&read_sgr(chars)),
        '0' | 'x' => {
            let digits: String = chars.by_ref().take(2).collect();
            let is_esc = match escape {
                '0' => digits == "33",
                _ => digits.eq_ignore_ascii_case("1b"),
            };
            if is_esc {
                format.push_str(&read_sgr(chars));
            }
        }
        other if PS1_DROPPED.contains(other) => {}
        other => format.push(other),
    }
}

/// Converts the text of `PS1` into a format of `prompt`.
fn ps1_format(inner: &str) -> String {
    let mut format = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                let escape = chars.next();
                ps1_escape(escape, &mut chars, &mut format);
            }
            '\u{1b}' => format.push_str(&read_sgr(&mut chars)),
            '$' if chars.peek() == Some(&'(') => {
                chars.next();
                let body = read_substitution(&mut chars);
                format.push_str(&substitution_placeholder(&body));
            }
            '`' => {
                for next in chars.by_ref() {
                    if next == '`' {
                        break;
                    }
                }
            }
            '{' => format.push_str("{{"),
            '}' => format.push_str("}}"),
            other => format.push(other),
        }
    }
    format
}

/// The statement for the text after `PS1=`, as it is written.
fn ps1_statement(value: &str) -> Option<SessionStatement> {
    let inner = ['\'', '"']
        .iter()
        .find_map(|quote| {
            value
                .strip_prefix(*quote)
                .and_then(|rest| rest.strip_suffix(*quote))
        })
        .unwrap_or(value);
    let format = ps1_format(inner);
    statement(format!("prompt {}", quote(&format)), "S04")
}

// PowerShell.

/// Splits a PowerShell statement into words at white space outside quotes,
/// braces and parentheses. Quotes are kept, so that a script block stays
/// whole.
fn power_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut depth = 0_i32;
    let mut quote_char: Option<char> = None;
    for ch in line.chars() {
        match quote_char {
            Some(open) => {
                current.push(ch);
                if ch == open {
                    quote_char = None;
                }
            }
            None => match ch {
                '"' | '\'' => {
                    quote_char = Some(ch);
                    current.push(ch);
                }
                '{' | '(' => {
                    depth += 1;
                    current.push(ch);
                }
                '}' | ')' => {
                    depth -= 1;
                    current.push(ch);
                }
                ' ' | '\t' if depth == 0 => {
                    if !current.is_empty() {
                        words.push(std::mem::take(&mut current));
                    }
                }
                other => current.push(other),
            },
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// The text of a PowerShell word without its quotes.
fn power_text(word: &str) -> String {
    for quote_char in ['"', '\''] {
        if let Some(inner) = word
            .strip_prefix(quote_char)
            .and_then(|rest| rest.strip_suffix(quote_char))
        {
            return inner.to_owned();
        }
    }
    word.to_owned()
}

/// The parameters of a cmdlet: named ones (`-Name value`, by a name or a
/// prefix of at least two letters of one of `names`) and positional ones.
fn power_parameters(
    words: &[String],
    names: &[&'static str],
) -> Option<(BTreeMap<&'static str, String>, Vec<String>)> {
    let mut named = BTreeMap::new();
    let mut positional = Vec::new();
    let mut index = 0;
    while let Some(word) = words.get(index) {
        index += 1;
        if let Some(given) = word.strip_prefix('-').filter(|given| given.len() >= 2) {
            let lowered = given.to_ascii_lowercase();
            let name = names
                .iter()
                .find(|name| name.to_ascii_lowercase().starts_with(&lowered))?;
            named.insert(*name, power_text(words.get(index)?));
            index += 1;
        } else {
            positional.push(power_text(word));
        }
    }
    Some((named, positional))
}

/// Translates a statement written for PowerShell. Returns `None` when the
/// line is not a statement that configures the session or has no translation.
#[must_use]
pub fn translate_powershell(line: &str) -> Option<SessionStatement> {
    let line = line.trim();
    if let Some(body) = line
        .get(..8)
        .filter(|head| head.eq_ignore_ascii_case("function"))
        .map(|_| line[8..].trim_start())
    {
        return power_function_prompt(body);
    }
    let words = power_words(line);
    let (first, rest) = words.split_first()?;
    match first.to_ascii_lowercase().as_str() {
        "set-alias" | "new-alias" | "sal" | "nal" => power_alias(rest),
        "set-psreadlineoption" => power_option(rest),
        "set-psreadlinekeyhandler" => power_key_handler(rest),
        _ => None,
    }
}

/// Translates the PowerShell alias command.
fn power_alias(rest: &[String]) -> Option<SessionStatement> {
    let (named, positional) =
        power_parameters(rest, &["Name", "Value", "Description", "Option", "Scope"])?;
    let mut positional = positional.into_iter();
    let name = named.get("Name").cloned().or_else(|| positional.next())?;
    let value = named.get("Value").cloned().or_else(|| positional.next())?;
    statement(format!("alias {name} = {}", quote(&value)), "S11")
}

/// Translates the PowerShell option command.
fn power_option(rest: &[String]) -> Option<SessionStatement> {
    let (named, _) = power_parameters(rest, &["EditMode"])?;
    match named.get("EditMode")?.to_ascii_lowercase().as_str() {
        "vi" => statement("edit_mode vi".to_owned(), "S12"),
        "emacs" | "windows" => statement("edit_mode emacs".to_owned(), "S12"),
        _ => None,
    }
}

/// The functions of PSReadLine, in lower case, and the actions of the shell
/// that stand for them.
const POWER_ACTIONS: &[(&str, &str)] = &[
    ("acceptline", "accept"),
    ("clearscreen", "clear-screen"),
    ("killline", "kill-line"),
    ("backwardkillline", "kill-line-start"),
    ("backwarddeleteline", "kill-line-start"),
    ("backwardkillword", "kill-word-left"),
    ("killword", "kill-word-right"),
    ("backwardword", "word-left"),
    ("nextword", "word-right"),
    ("forwardword", "word-right"),
    ("backwardchar", "left"),
    ("forwardchar", "right"),
    ("beginningofline", "line-start"),
    ("endofline", "line-end"),
    ("reversesearchhistory", "history-search"),
    ("previoushistory", "history-previous"),
    ("nexthistory", "history-next"),
    ("yank", "yank"),
    ("undo", "undo"),
    ("redo", "redo"),
    ("complete", "complete"),
    ("menucomplete", "complete"),
    ("tabcompletenext", "complete"),
    ("addline", "newline"),
];

/// The action of the shell for a function of PSReadLine.
fn power_action(function: &str) -> Option<&'static str> {
    let lowered = function.to_ascii_lowercase();
    POWER_ACTIONS
        .iter()
        .find(|(name, _)| *name == lowered)
        .map(|(_, action)| *action)
}

/// The names of keys of PSReadLine, in lower case, and their names in the
/// shell.
const POWER_KEYS: &[(&str, &str)] = &[
    ("uparrow", "up"),
    ("downarrow", "down"),
    ("leftarrow", "left"),
    ("rightarrow", "right"),
    ("spacebar", "space"),
    ("escape", "esc"),
    ("tab", "tab"),
    ("enter", "enter"),
    ("backspace", "backspace"),
    ("delete", "delete"),
    ("home", "home"),
    ("end", "end"),
    ("pageup", "pageup"),
    ("pagedown", "pagedown"),
];

/// The key of the shell for a key of PSReadLine written `Ctrl+x`, `Alt+f`,
/// `UpArrow`.
fn power_key(key: &str) -> Option<String> {
    let mut parts: Vec<&str> = key.split('+').collect();
    let name = parts.pop()?.to_ascii_lowercase();
    let mut written: Vec<String> = Vec::new();
    for modifier in parts {
        written.push(match modifier.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "ctrl".to_owned(),
            "alt" => "alt".to_owned(),
            "shift" => "shift".to_owned(),
            _ => return None,
        });
    }
    let named = POWER_KEYS
        .iter()
        .find(|(power, _)| *power == name)
        .map(|(_, shell)| (*shell).to_owned());
    written.push(match named {
        Some(shell) => shell,
        None if name.chars().count() == 1 || is_function_key(&name) => name,
        None => return None,
    });
    Some(written.join("-"))
}

/// Reports whether the name is the name of a function key.
fn is_function_key(name: &str) -> bool {
    name.strip_prefix('f')
        .and_then(|number| number.parse::<u8>().ok())
        .is_some_and(|number| (1..=12).contains(&number))
}

/// Translates the PowerShell key handler command.
fn power_key_handler(rest: &[String]) -> Option<SessionStatement> {
    let (named, positional) = power_parameters(
        rest,
        &[
            "Chord",
            "Key",
            "Function",
            "ScriptBlock",
            "BriefDescription",
            "Description",
            "ViMode",
        ],
    )?;
    if named.contains_key("ScriptBlock") {
        return None;
    }
    let mut positional = positional.into_iter();
    let key = named
        .get("Key")
        .or_else(|| named.get("Chord"))
        .cloned()
        .or_else(|| positional.next())?;
    let function = named
        .get("Function")
        .cloned()
        .or_else(|| positional.next())?;
    let normal = named
        .get("ViMode")
        .is_some_and(|mode| mode.eq_ignore_ascii_case("command"));
    let state = if normal { "normal " } else { "" };
    statement(
        format!(
            "bind {state}{} {}",
            quote(&power_key(&key)?),
            power_action(&function)?
        ),
        "S13",
    )
}

/// Translates `prompt { "text" }` of the statement `function prompt { … }`.
fn power_function_prompt(body: &str) -> Option<SessionStatement> {
    let after_name = body.strip_prefix("prompt").or_else(|| {
        body.get(..6)
            .filter(|name| name.eq_ignore_ascii_case("prompt"))
            .map(|_| &body[6..])
    })?;
    let block = after_name.trim();
    let inner = block.strip_prefix('{')?.strip_suffix('}')?.trim();
    let inner = inner.strip_prefix("return").map_or(inner, str::trim_start);
    let literal = ['"', '\''].iter().find_map(|quote| {
        inner
            .strip_prefix(*quote)
            .and_then(|rest| rest.strip_suffix(*quote))
            .filter(|text| !text.contains(*quote))
    })?;
    let format = power_prompt_format(literal)?;
    statement(format!("prompt {}", quote(&format)), "S14")
}

/// The patterns of a PowerShell prompt text and their placeholders.
const POWER_PLACEHOLDERS: &[(&str, &str)] = &[
    (
        "$($executionContext.SessionState.Path.CurrentLocation)",
        "{dir}",
    ),
    ("$($PWD.Path)", "{dir}"),
    ("$(Get-Location)", "{dir}"),
    ("$($PWD)", "{dir}"),
    ("$env:USERNAME", "{user}"),
    ("$env:COMPUTERNAME", "{host}"),
    ("$env:USER", "{user}"),
    ("$env:HOSTNAME", "{host}"),
    ("$PWD", "{dir}"),
    ("$('>' * ($nestedPromptLevel + 1))", ">"),
    ("`n", "{nl}"),
    ("`e[0m", "{reset}"),
    ("`e[1m", "{bold}"),
    ("`e[31m", "{red}"),
    ("`e[32m", "{green}"),
    ("`e[33m", "{yellow}"),
    ("`e[34m", "{blue}"),
    ("`e[35m", "{magenta}"),
    ("`e[36m", "{cyan}"),
];

/// The format of `prompt` for the text of a PowerShell prompt, or `None` when
/// the text calls anything else.
fn power_prompt_format(text: &str) -> Option<String> {
    let mut rest = text.replace('{', "{{").replace('}', "}}");
    for (pattern, placeholder) in POWER_PLACEHOLDERS {
        let pattern = pattern.replace('{', "{{").replace('}', "}}");
        rest = rest.replace(&pattern, placeholder);
    }
    (!expands(&rest)).then_some(rest)
}

// Files.

/// Keywords that open a compound command of a shell script.
const BLOCK_OPENERS: &[&str] = &["if", "for", "while", "until", "case", "select"];

/// Keywords that close a compound command of a shell script.
const BLOCK_CLOSERS: &[&str] = &["fi", "done", "esac"];

/// Joins the lines that end with a backslash into logical lines; each one is
/// returned with the number of its first line.
fn logical_lines(text: &str) -> Vec<(usize, String)> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut first = 0;
    for (index, line) in text.lines().enumerate() {
        if current.is_empty() {
            first = index + 1;
        }
        match line.strip_suffix('\\') {
            Some(continued) => current.push_str(continued),
            None => {
                current.push_str(line);
                lines.push((first, std::mem::take(&mut current)));
            }
        }
    }
    if !current.is_empty() {
        lines.push((first, current));
    }
    lines
}

/// Translates the statements of a file of `dialect`. Statements inside a
/// compound command of bash or inside a block of PowerShell that is not a
/// `function prompt` are skipped as a whole.
#[must_use]
pub fn translate_rc(text: &str, dialect: Dialect) -> RcTranslation {
    let mut result = RcTranslation::default();
    let mut depth = 0_i32;
    let mut pending: Option<(usize, String)> = None;
    for (number, line) in logical_lines(text) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let (start, statement_text) = match pending.take() {
            Some((start, mut text)) => {
                text.push('\n');
                text.push_str(trimmed);
                (start, text)
            }
            None => (number, trimmed.to_owned()),
        };
        let braces = brace_balance(&statement_text);
        if braces > 0 && dialect == Dialect::PowerShell {
            pending = Some((start, statement_text));
            continue;
        }
        if dialect == Dialect::Bash {
            let first = statement_text.split_whitespace().next().unwrap_or_default();
            if BLOCK_OPENERS.contains(&first) || braces > 0 {
                depth += 1;
                if depth == 1 {
                    result.skipped.push(Skipped {
                        line: start,
                        text: statement_text,
                    });
                }
                continue;
            }
            if BLOCK_CLOSERS.contains(&first) || (statement_text == "}" && depth > 0) {
                depth = (depth - 1).max(0);
                continue;
            }
            if depth > 0 {
                continue;
            }
        }
        let translated = match dialect {
            Dialect::Bash => translate_bash(&statement_text),
            Dialect::PowerShell => translate_powershell(&statement_text),
        };
        match translated {
            Some(found) => result.statements.push(found.text),
            None => result.skipped.push(Skipped {
                line: start,
                text: statement_text,
            }),
        }
    }
    if let Some((line, text)) = pending {
        result.skipped.push(Skipped { line, text });
    }
    result
}

/// Opened braces minus closed braces outside quotes.
fn brace_balance(text: &str) -> i32 {
    let mut balance = 0;
    let mut quote_char: Option<char> = None;
    for ch in text.chars() {
        match (quote_char, ch) {
            (Some(open), _) if ch == open => quote_char = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote_char = Some(ch),
            (None, '{') => balance += 1,
            (None, '}') => balance -= 1,
            _ => {}
        }
    }
    balance
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the text of the bash translation of the line for the tests.
    fn bash(line: &str) -> String {
        translate_bash(line).expect(line).text
    }

    /// Returns the text of the PowerShell translation of the line for the tests.
    fn power(line: &str) -> String {
        translate_powershell(line).expect(line).text
    }

    /// Covers the case: aliases are translated.
    #[test]
    fn aliases_are_translated() {
        assert_eq!(bash("alias ll='ls -l'"), "alias ll = \"ls -l\"");
        assert_eq!(bash("alias gs=\"git status\""), "alias gs = \"git status\"");
        assert_eq!(bash("alias a=b c=d"), "alias a = \"b\"\nalias c = \"d\"");
        assert_eq!(bash("alias ll"), "alias ll");
        assert_eq!(bash("alias"), "alias");
        assert_eq!(bash("unalias ll gs"), "unalias ll gs");
        assert_eq!(bash("unalias -a"), "unalias -a");
        assert!(translate_bash("alias a=").is_none());
    }

    /// Covers the case: source takes a literal path or the home directory.
    #[test]
    fn source_takes_a_literal_path_or_the_home_directory() {
        assert_eq!(bash("source ~/.bashrc.d/x"), "source \"~/.bashrc.d/x\"");
        assert_eq!(bash(". /etc/profile"), "source \"/etc/profile\"");
        assert_eq!(bash("source $HOME/.aliases"), "source \"~/.aliases\"");
        assert!(translate_bash("source $DIR/x").is_none());
        assert!(translate_bash("source a b").is_none());
    }

    /// Covers the case: the prompt variable becomes a format.
    #[test]
    fn the_prompt_variable_becomes_a_format() {
        assert_eq!(
            bash("PS1='\\u@\\h:\\w\\$ '"),
            "prompt \"{user}@{host}:{dir}{sigil} \""
        );
        assert_eq!(
            bash("export PS1=\"\\W \\t\\n> \""),
            "prompt \"{dirname} {time}{nl}> \""
        );
        assert_eq!(
            bash("PS1='\\[\\e[32m\\]\\u\\[\\e[0m\\] {x}'"),
            "prompt \"{green}{user}{reset} {{x}}\""
        );
        assert_eq!(
            bash("PS1='\\w$(__git_ps1 \" [%s]\") \\$ '"),
            "prompt \"{dir}{git: [|]} {sigil} \""
        );
        assert_eq!(bash("PS1='$(date) > '"), "prompt \" > \"");
        assert_eq!(bash("PS1='\\[\\033[1;31m\\]x'"), "prompt \"{bold}{red}x\"");
    }

    /// Covers the case: the edit mode and the history are translated.
    #[test]
    fn the_edit_mode_and_the_history_are_translated() {
        assert_eq!(bash("set -o vi"), "edit_mode vi");
        assert_eq!(bash("set -o emacs"), "edit_mode emacs");
        assert_eq!(bash("set +o vi"), "edit_mode emacs");
        assert_eq!(bash("bind 'set editing-mode vi'"), "edit_mode vi");
        assert!(translate_bash("set -e").is_none());
        assert_eq!(bash("history"), "shell_history");
        assert_eq!(bash("history 20"), "shell_history 20");
        assert!(translate_bash("history -c").is_none());
        assert_eq!(bash("fc -ln -5"), "fc -l -n -5");
        assert_eq!(bash("fc -s a=b git"), "fc -s a=b git");
        assert_eq!(bash("fc -e vim 3"), "fc -e vim 3");
    }

    /// Covers the case: key bindings are translated.
    #[test]
    fn key_bindings_are_translated() {
        assert_eq!(
            bash("bind '\"\\C-x\": clear-screen'"),
            "bind \"ctrl-x\" clear-screen"
        );
        assert_eq!(
            bash("bind '\"\\M-f\": forward-word'"),
            "bind \"alt-f\" word-right"
        );
        assert_eq!(
            bash("bind '\"\\ef\": forward-word'"),
            "bind \"alt-f\" word-right"
        );
        assert_eq!(
            bash("bind -m vi-command '\"x\": undo'"),
            "bind normal \"x\" undo"
        );
        assert_eq!(
            bash("bind '\"\\C-g\": \"git status\"'"),
            "bind \"ctrl-g\" insert \"git status\""
        );
        assert!(translate_bash("bind -x '\"\\C-x\": fn'").is_none());
        assert!(translate_bash("bind '\"\\e[A\": history-search-backward'").is_none());
    }

    /// Covers the case: completions are translated.
    #[test]
    fn completions_are_translated() {
        assert_eq!(
            bash("complete -W 'start stop' svc"),
            "complete svc words: \"start stop\""
        );
        assert_eq!(
            bash("complete -f -d tool"),
            "complete tool args: files args: directories"
        );
        assert_eq!(
            bash("complete -A hostname ssh scp"),
            "complete ssh args: ssh-hosts\ncomplete scp args: ssh-hosts"
        );
        assert!(translate_bash("complete -F _fn cmd").is_none());
        assert_eq!(
            bash("compgen -W 'a b c' -- b"),
            "complete list words: \"a b c\" prefix: \"b\""
        );
        assert_eq!(
            bash("compgen -f x"),
            "complete list args: files prefix: \"x\""
        );
        assert!(translate_bash("compgen -u").is_none());
    }

    /// Covers the case: other statements are not session statements.
    #[test]
    fn other_statements_are_not_session_statements() {
        for line in [
            "ls -l",
            "cd /tmp",
            "echo hi | wc",
            "export PATH=/x",
            "x=1",
            "alias a='b' && c",
            "",
        ] {
            assert!(translate_bash(line).is_none(), "{line}");
        }
    }

    /// Covers the case: powershell aliases options and key handlers are translated.
    #[test]
    fn powershell_aliases_options_and_key_handlers_are_translated() {
        assert_eq!(
            power("Set-Alias ll Get-ChildItem"),
            "alias ll = \"Get-ChildItem\""
        );
        assert_eq!(power("New-Alias -Name g -Value 'git'"), "alias g = \"git\"");
        assert_eq!(power("sal -na x -va y"), "alias x = \"y\"");
        assert_eq!(power("Set-PSReadLineOption -EditMode Vi"), "edit_mode vi");
        assert_eq!(
            power("Set-PSReadLineOption -EditMode Windows"),
            "edit_mode emacs"
        );
        assert_eq!(
            power("Set-PSReadLineKeyHandler -Key Ctrl+x -Function ClearScreen"),
            "bind \"ctrl-x\" clear-screen"
        );
        assert_eq!(
            power("Set-PSReadLineKeyHandler -Chord UpArrow -Function PreviousHistory"),
            "bind \"up\" history-previous"
        );
        assert!(
            translate_powershell("Set-PSReadLineKeyHandler -Key F2 -ScriptBlock { x }").is_none()
        );
        assert!(translate_powershell("Set-PSReadLineOption -BellStyle None").is_none());
    }

    /// Covers the case: the powershell prompt function is translated.
    #[test]
    fn the_powershell_prompt_function_is_translated() {
        assert_eq!(
            power("function prompt { \"PS $PWD> \" }"),
            "prompt \"PS {dir}> \""
        );
        assert_eq!(
            power(
                "function prompt { return \"$env:USERNAME@$env:COMPUTERNAME $(Get-Location)`n> \" }"
            ),
            "prompt \"{user}@{host} {dir}{nl}> \""
        );
        assert!(translate_powershell("function prompt { Get-Date }").is_none());
        assert!(translate_powershell("function prompt { \"$(Get-Date) \" }").is_none());
        assert!(translate_powershell("function other { \"x\" }").is_none());
    }

    /// Covers the case: a bash file is translated statement by statement.
    #[test]
    fn a_bash_file_is_translated_statement_by_statement() {
        let file = "# profile\nalias ll='ls -l'\n\nif [ -f ~/.x ]; then\n  alias hidden=a\nfi\nPS1='\\u \\$ '\nfunction f() {\n  echo hi\n}\nexport PATH=/x\nset -o vi\nalias long='a \\\n b'\n";
        let translation = translate_rc(file, Dialect::Bash);
        assert_eq!(
            translation.statements,
            [
                "alias ll = \"ls -l\"",
                "prompt \"{user} {sigil} \"",
                "edit_mode vi",
                "alias long = \"a  b\"",
            ]
        );
        let skipped: Vec<(usize, &str)> = translation
            .skipped
            .iter()
            .map(|entry| {
                (
                    entry.line,
                    entry.text.split_whitespace().next().unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(skipped, [(4, "if"), (8, "function"), (11, "export")]);
    }

    /// Covers the case: a powershell profile keeps the prompt block whole.
    #[test]
    fn a_powershell_profile_keeps_the_prompt_block_whole() {
        let file = "Set-Alias ll Get-ChildItem\nfunction prompt {\n  \"PS $PWD> \"\n}\nImport-Module posh-git\n";
        let translation = translate_rc(file, Dialect::PowerShell);
        assert_eq!(
            translation.statements,
            ["alias ll = \"Get-ChildItem\"", "prompt \"PS {dir}> \""]
        );
        assert_eq!(translation.skipped.len(), 1);
        assert_eq!(translation.skipped[0].line, 5);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
