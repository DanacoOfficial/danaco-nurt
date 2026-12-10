// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-help::consistency
// Responsibility:   Consistency of program texts with the catalog.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Consistency of program texts with the catalog.
//!
//! Examples in the help, in the description layers, in guides and in command
//! pages name commands, parameters and enumeration values. This module
//! checks those names against the catalog without parsing the whole language:
//! it splits a program into stages and words and compares the command of each
//! stage and every `name:` argument with the catalog.

use nurt_contracts::bound::STAGE_CALL_PARAMETERS;

use crate::catalog::Catalog;

/// Words that are valid values of an enumeration parameter in any command.
const LITERAL_WORDS: &[&str] = &["true", "false", "null"];

/// Checks the programs in `text`, one program per line, and returns one
/// message for each name the catalog does not know.
///
/// Lines that only open or close a construct (`steps {`, `}`) are skipped.
///
/// Lines that start with `|>` continue the previous line and are checked as
/// stages. Words that follow `@name` references and expressions are not
/// checked.
///
/// # Examples
///
/// ```
/// # use nurt_help::catalog::Catalog;
/// # use nurt_help::docs::Docs;
/// # fn main() -> Result<(), nurt_help::catalog::CatalogError> {
/// # let index = "format = \"nurt-catalog-index/1\"\ntotal = 1\n[[file]]\nname = \"core\"\nfile = \"core.toml\"\nsummary = \"Core.\"\ncommands = 1\n";
/// # let core = "format = \"nurt-catalog/1\"\ngroup = \"core\"\nsummary = \"Core.\"\n[[command]]\nname = \"count\"\ncategory = \"transform\"\nreversibility = \"read\"\neffect = \"read\"\nimplementation = \"builtin\"\ninput = [\"any\"]\noutput = [\"int\"]\nsummary = \"Count.\"\n";
/// # let catalog = Catalog::from_sources(index, &[("core.toml", core)], Docs::empty())?;
/// use nurt_help::consistency::check_program;
///
/// assert!(check_program(&catalog, "count").is_empty());
/// assert_eq!(check_program(&catalog, "cuont").len(), 1);
/// # Ok(())
/// # }
/// ```
#[must_use]
pub fn check_program(catalog: &Catalog, text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let mut declarations = false;
    for line in text.lines() {
        let line = line.trim();
        if declarations {
            declarations = line != "}";
            continue;
        }
        if line == "params {" {
            declarations = true;
            continue;
        }
        if line.is_empty() || line.starts_with('#') || is_construct_frame(line) {
            continue;
        }
        for stage in split_stages(line) {
            check_stage(catalog, &stage, &mut problems);
        }
    }
    problems
}

/// Whether the line only opens or closes a construct (`steps {`, `} otherwise {`,
/// `}`); the pipelines inside a construct are checked line by line.
fn is_construct_frame(line: &str) -> bool {
    if line == "}" || line.starts_with("} ") {
        return true;
    }
    let first = line.split_whitespace().next().unwrap_or_default();
    line.ends_with('{')
        && matches!(
            first,
            "steps"
                | "when"
                | "each"
                | "while"
                | "repeat"
                | "define"
                | "otherwise"
                | "try"
                | "on_exit"
        )
}

fn check_stage(catalog: &Catalog, stage: &str, problems: &mut Vec<String>) {
    let words = split_words(stage);
    let mut words = words.as_slice();
    let mut bound = false;
    if let [first, _, third, rest @ ..] = words
        && first == "let"
        && third == "="
    {
        words = rest;
        bound = true;
    }
    let Some(first) = words.first() else {
        return;
    };
    if bound && starts_an_expression(first) {
        return;
    }
    if first.starts_with('@') || first.starts_with("...") {
        return;
    }
    let Some(spec) = catalog.command(first) else {
        problems.push(format!("unknown command `{first}`"));
        return;
    };
    if spec.name == "select" {
        return;
    }
    for (position, word) in words.iter().enumerate().skip(1) {
        let Some(name) = word
            .strip_suffix(':')
            .filter(|name| is_parameter_name(name))
        else {
            continue;
        };
        let Some(param) = spec.param(name) else {
            if name != "preview" && !STAGE_CALL_PARAMETERS.contains(&name) {
                problems.push(format!("command `{}` has no parameter `{name}`", spec.name));
            }
            continue;
        };
        let value = words.get(position + 1).map(String::as_str);
        if let Some(value) = value.filter(|value| is_bare_word(value))
            && !param.values.is_empty()
            && !param.values.iter().any(|allowed| allowed == value)
            && !LITERAL_WORDS.contains(&value)
        {
            problems.push(format!(
                "`{value}` is not a value of `{}` parameter `{name}`",
                spec.name
            ));
        }
    }
}

/// Whether the right side of a `let` is an expression rather than a
/// pipeline: it starts with a literal, `-`, `not`, `(`, `[` or `{`.
fn starts_an_expression(word: &str) -> bool {
    word.starts_with(|ch: char| ch.is_ascii_digit() || "\"-([{".contains(ch))
        || word.starts_with("r\"")
        || word.starts_with("r#")
        || matches!(word, "not" | "true" | "false" | "null")
}

fn is_parameter_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

fn is_bare_word(text: &str) -> bool {
    is_parameter_name(text)
}

/// Position state while scanning a program.
#[derive(Default)]
struct Scan {
    in_string: bool,
    in_regex: bool,
    escaped: bool,
    depth: usize,
    /// Number of `#` read so far after the `r` of a raw text; set until the
    /// opening quote.
    raw_opening: Option<usize>,
    /// Number of `#` that close the raw text being read, when inside one.
    raw_hashes: Option<usize>,
    /// Number of `#` still needed after a quote to close the raw text.
    raw_closing: Option<usize>,
}

impl Scan {
    /// Advances over `ch` and tells whether it is at the top level, outside
    /// strings, regular expressions and brackets.
    fn step(&mut self, previous: Option<char>, ch: char, next: Option<char>) -> bool {
        if let Some(hashes) = self.raw_hashes {
            self.step_in_raw(hashes, ch);
            return false;
        }
        if let Some(hashes) = self.raw_opening {
            match ch {
                '#' => {
                    self.raw_opening = Some(hashes + 1);
                    return false;
                }
                '"' => {
                    self.raw_opening = None;
                    self.raw_hashes = Some(hashes);
                    self.raw_closing = None;
                    return false;
                }
                _ => self.raw_opening = None,
            }
        }
        if self.escaped {
            self.escaped = false;
            return false;
        }
        if self.in_string || self.in_regex {
            match ch {
                '\\' => self.escaped = true,
                '"' if self.in_string => self.in_string = false,
                '/' if self.in_regex => self.in_regex = false,
                _ => {}
            }
            return false;
        }
        match ch {
            '"' => {
                self.in_string = true;
                false
            }
            'r' if starts_raw_text(previous, next) => {
                self.raw_opening = Some(0);
                self.depth == 0
            }
            '/' if starts_regex(previous, next) => {
                self.in_regex = true;
                false
            }
            '(' | '[' | '{' => {
                self.depth += 1;
                false
            }
            ')' | ']' | '}' => {
                self.depth = self.depth.saturating_sub(1);
                false
            }
            _ => self.depth == 0,
        }
    }
}

impl Scan {
    /// Advances over `ch` inside a raw text, which has no escapes and ends at
    /// a quote followed by `hashes` hash characters.
    fn step_in_raw(&mut self, hashes: usize, ch: char) {
        let left = match (ch, self.raw_closing) {
            ('"', _) => hashes,
            ('#', Some(left)) => left.saturating_sub(1),
            _ => {
                self.raw_closing = None;
                return;
            }
        };
        if left == 0 {
            self.raw_hashes = None;
            self.raw_closing = None;
        } else {
            self.raw_closing = Some(left);
        }
    }
}

/// Tells whether an `r` starts a raw text: it stands where a word starts and
/// is followed by a quote or by the hash characters of the delimiter.
fn starts_raw_text(previous: Option<char>, next: Option<char>) -> bool {
    let word_start = previous.is_none_or(|ch| !(ch.is_alphanumeric() || ch == '_'));
    word_start && matches!(next, Some('"' | '#'))
}

fn starts_regex(previous: Option<char>, next: Option<char>) -> bool {
    let after_space = previous.is_none_or(|ch| ch.is_whitespace() || matches!(ch, '(' | '[' | ','));
    after_space && next.is_some_and(|ch| !ch.is_whitespace())
}

fn split_stages(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut scan = Scan::default();
    let mut stages = Vec::new();
    let mut current = String::new();
    let mut index = 0;
    while let Some(&current_char) = chars.get(index) {
        let previous = index.checked_sub(1).and_then(|at| chars.get(at).copied());
        let next = chars.get(index + 1).copied();
        let top = scan.step(previous, current_char, next);
        if top && current_char == '|' && next == Some('>') {
            stages.push(std::mem::take(&mut current));
            index += 2;
            continue;
        }
        current.push(current_char);
        index += 1;
    }
    stages.push(current);
    stages
        .into_iter()
        .map(|stage| stage.trim().to_owned())
        .filter(|stage| !stage.is_empty())
        .collect()
}

fn split_words(stage: &str) -> Vec<String> {
    let chars: Vec<char> = stage.chars().collect();
    let mut scan = Scan::default();
    let mut words = Vec::new();
    let mut current = String::new();
    for (index, ch) in chars.iter().enumerate() {
        let previous = index.checked_sub(1).and_then(|at| chars.get(at).copied());
        let next = chars.get(index + 1).copied();
        let top = scan.step(previous, *ch, next);
        if top && ch.is_whitespace() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
        } else {
            current.push(*ch);
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_are_split_at_top_level_pipes_only() {
        let stages =
            split_stages(r#"find "/a|>b" glob: "*.go" |> verify (run ["x"] |> count) |> count"#);
        assert_eq!(stages.len(), 3);
        assert_eq!(stages[2], "count");
    }

    #[test]
    fn words_keep_strings_lists_and_regular_expressions_whole() {
        let words = split_words(r#"search /a b\/c/i "/x y" glob: ["a", "b"]"#);
        assert_eq!(
            words,
            [
                "search",
                r"/a b\/c/i",
                r#""/x y""#,
                "glob:",
                r#"["a", "b"]"#
            ]
        );
    }

    #[test]
    fn a_raw_text_ending_in_a_backslash_closes_at_its_quote() {
        let words = split_words(r#"remove r"C:\dir\" glob: "x y""#);
        assert_eq!(words, ["remove", r#"r"C:\dir\""#, "glob:", r#""x y""#]);
    }

    #[test]
    fn a_hashed_raw_text_keeps_quotes_and_spaces() {
        let words = split_words(r##"write r#"say "hi" \"# "/a b""##);
        assert_eq!(words, ["write", r##"r#"say "hi" \"#"##, r#""/a b""#]);
        let stages = split_stages(r##"read r#"a "|>" b"# |> count"##);
        assert_eq!(stages.len(), 2);
    }

    #[test]
    fn a_letter_r_inside_a_word_does_not_start_a_raw_text() {
        let words = split_words(r#"bar "x y""#);
        assert_eq!(words, ["bar", r#""x y""#]);
    }

    #[test]
    fn division_is_not_a_regular_expression() {
        let words = split_words("filter size / 2 > 1");
        assert_eq!(words.len(), 6);
    }

    #[test]
    fn parameter_names_are_lowercase_identifiers() {
        assert!(is_parameter_name("exit_code"));
        assert!(!is_parameter_name("Exit"));
        assert!(!is_parameter_name("1x"));
        assert!(!is_parameter_name(""));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
