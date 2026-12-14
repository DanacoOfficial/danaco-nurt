// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::readline::inputrc
// Responsibility:   The init file of the line editor and the lines that `bind` takes.
// Dependencies:     keys, readline
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The init file of the line editor (`~/.inputrc`) and the lines that `bind`
//! takes: `set variable value`, `"keys": function`, `"keys": "macro"`,
//! `Control-a: function` and the conditionals `$if`, `$else`, `$endif` and
//! `$include`.

use super::keys::{key_name, translate};
use super::{Action, MapId, Readline};
use crate::runtime::completion::names::readline_functions;

/// Where the init file is read, for the conditionals.
#[derive(Debug, Clone)]
pub(crate) struct Context {
    /// The terminal name, for `$if term=`.
    pub(crate) term: String,
}

/// Returns whether a function of the line editor with this name exists.
pub(crate) fn is_function(name: &str) -> bool {
    readline_functions().contains(&name)
}

/// Reads the text of a quoted string at the start of `text`, up to the closing
/// quote; returns the content and the rest after the quote.
fn quoted(text: &str) -> Option<(&str, &str)> {
    let mut escaped = false;
    for (index, c) in text.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            return Some((&text[1..index], &text[index + 1..]));
        }
    }
    None
}

/// Applies one line of an init file or one argument of `bind`. Returns the
/// message of an error, as readline words it.
pub(crate) fn apply_line(readline: &mut Readline, map: MapId, line: &str) -> Result<(), String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(());
    }
    if let Some(rest) = line
        .strip_prefix("set ")
        .or_else(|| line.strip_prefix("set\t"))
    {
        let rest = rest.trim_start();
        let (name, value) = match rest.split_once(char::is_whitespace) {
            Some((name, value)) => (name, value.trim()),
            None => (rest, ""),
        };
        return readline.set_variable(name, value);
    }
    let (keys, rest) = if line.starts_with('"') {
        match quoted(line) {
            Some((text, rest)) => (translate(text), rest),
            None => return Err(format!("{line}: no closing `\"' in key binding")),
        }
    } else {
        let Some(colon) = line.find(':') else {
            // A line of words without a colon is passed over.
            return if line.contains(char::is_whitespace) {
                Ok(())
            } else {
                Err(format!("{line}: no key sequence terminator"))
            };
        };
        match key_name(line[..colon].trim()) {
            Some(keys) => (keys, &line[colon..]),
            None => return Err(format!("{}: no key sequence terminator", line)),
        }
    };
    let Some(value) = rest.trim_start().strip_prefix(':') else {
        return Err(format!("{line}: no key sequence terminator"));
    };
    let value = value.trim();
    if value.starts_with('"') {
        let Some((text, _)) = quoted(value) else {
            return Err(format!("{line}: no closing `\"' in key binding"));
        };
        readline.bind(map, &keys, Action::Macro(translate(text)));
    } else {
        let name = value.split_whitespace().next().unwrap_or("");
        if is_function(name) {
            readline.bind(map, &keys, Action::Function(name.to_owned()));
        }
    }
    Ok(())
}

/// Applies the text of an init file; returns the line numbers and the messages
/// of the lines that failed. `read` loads the file of an `$include`.
pub(crate) fn apply_text(
    readline: &mut Readline,
    text: &str,
    context: &Context,
    read: &dyn Fn(&str) -> Option<String>,
    depth: usize,
) -> Vec<(usize, String)> {
    let mut errors = Vec::new();
    // For each open `$if`: whether its branch is active and whether the
    // enclosing branches are.
    let mut stack: Vec<(bool, bool)> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        let active = stack.iter().all(|(on, _)| *on);
        if let Some(rest) = trimmed.strip_prefix("$if") {
            let condition = condition_holds(readline, rest.trim(), context);
            stack.push((condition, condition));
            continue;
        }
        if trimmed.starts_with("$else") {
            if let Some(top) = stack.last_mut() {
                top.0 = !top.1;
            }
            continue;
        }
        if trimmed.starts_with("$endif") {
            stack.pop();
            continue;
        }
        if !active {
            continue;
        }
        if let Some(path) = trimmed.strip_prefix("$include") {
            if depth < 8
                && let Some(included) = read(path.trim())
            {
                errors.extend(apply_text(readline, &included, context, read, depth + 1));
            }
            continue;
        }
        let map = readline.current_map();
        if let Err(message) = apply_line(readline, map, line) {
            errors.push((number + 1, message));
        }
    }
    errors
}

/// Evaluates the condition of a `$if`.
fn condition_holds(readline: &Readline, condition: &str, context: &Context) -> bool {
    if let Some(mode) = condition.strip_prefix("mode=") {
        return mode.trim() == if readline.vi_mode() { "vi" } else { "emacs" };
    }
    if let Some(term) = condition.strip_prefix("term=") {
        let term = term.trim();
        return context.term == term || context.term.split('-').next() == Some(term);
    }
    if let Some(version) = condition.strip_prefix("version") {
        return !version.is_empty();
    }
    condition.eq_ignore_ascii_case("bash")
}

#[cfg(test)]
mod tests {
    use super::{Context, apply_line, apply_text};
    use crate::runtime::readline::{Action, MapId, Readline};

    /// Covers the case: binds keys and sets variables.
    #[test]
    fn binds_keys_and_sets_variables() {
        let mut readline = Readline::default();
        assert!(apply_line(&mut readline, MapId::Emacs, "\"\\C-a\": kill-line").is_ok());
        assert_eq!(
            readline.map(MapId::Emacs).action_of(&[1]),
            Some(&Action::Function("kill-line".to_owned()))
        );
        assert!(apply_line(&mut readline, MapId::Emacs, "set editing-mode vi").is_ok());
        assert!(apply_line(&mut readline, MapId::Emacs, "nosuch").is_err());
    }

    /// Covers the case: follows conditionals.
    #[test]
    fn follows_conditionals() {
        let mut readline = Readline::default();
        let context = Context {
            term: "xterm".to_owned(),
        };
        let text = "$if mode=vi\nset bell-style none\n$else\nset bell-style visible\n$endif\n";
        let errors = apply_text(&mut readline, text, &context, &|_| None, 0);
        assert!(errors.is_empty());
        assert_eq!(readline.variable("bell-style"), Some("visible"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
