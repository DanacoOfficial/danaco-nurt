// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::fish
// Responsibility:   Import of the declarative completion files of fish (`complete -c …`).
// Dependencies:     completion
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Import of the declarative completion files of fish.
//!
//! A file of fish completions (`share/fish/completions/git.fish`, the files of
//! `~/.config/fish/completions`) is a list of statements
//! `complete -c PROGRAM [options]`. The statements that only declare words are
//! imported as [`Rule`]s:
//!
//! | Option of fish | Imported as |
//! |---|---|
//! | `-c`, `--command` | the program |
//! | `-s X`, `-o X` | the flag `-X` |
//! | `-l X` | the flag `--X` |
//! | `-d`, `--description` | the description |
//! | `-a`, `--arguments` | the words, a word and its description separated by a tab |
//! | `-F`, `--force-files` | the files |
//! | `-n`, `--condition` | `__fish_use_subcommand` and `__fish_seen_subcommand_from a b` only |
//!
//! A statement whose arguments run a command (`-a '(…)'`), whose condition is
//! not one of the two above, or that erases (`-e`) is counted as skipped:
//! nothing is run to read a completion file.

use super::completion::{Kind, Rule, Source};

/// What an import found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Imported {
    /// The rules of the statements that were understood.
    pub rules: Vec<Rule>,
    /// The number of `complete` statements that were not imported.
    pub skipped: usize,
}

/// Reads the text of a fish completion file.
#[must_use]
pub fn parse(text: &str) -> Imported {
    let mut imported = Imported::default();
    for statement in logical_lines(text) {
        let Some(words) = split(&statement) else {
            continue;
        };
        if words.first().map(String::as_str) != Some("complete") {
            continue;
        }
        match read_statement(words.get(1..).unwrap_or_default()) {
            Some(rules) => imported.rules.extend(rules),
            None => imported.skipped += 1,
        }
    }
    imported
}

/// Lines joined where one ends with a backslash; comments and empty lines
/// are left out.
fn logical_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        match line.strip_suffix('\\') {
            Some(continued) => {
                current.push_str(continued);
                current.push(' ');
            }
            None => {
                current.push_str(line);
                let statement = std::mem::take(&mut current);
                let trimmed = statement.trim();
                if !trimmed.is_empty() && !trimmed.starts_with('#') {
                    lines.push(trimmed.to_owned());
                }
            }
        }
    }
    lines
}

/// Reads a quoted text after its opening `quote` into `current`. A backslash
/// before the quote, before another backslash and, in double quotes, before
/// `$` is dropped; any other escape is kept. `None` for an unterminated quote.
fn read_quoted(chars: &mut std::str::Chars<'_>, current: &mut String, quote: char) -> Option<()> {
    loop {
        match chars.next()? {
            ch if ch == quote => return Some(()),
            '\\' => {
                let escaped = chars.next()?;
                let dropped =
                    escaped == quote || escaped == '\\' || (quote == '"' && escaped == '$');
                if !dropped {
                    current.push('\\');
                }
                current.push(escaped);
            }
            other => current.push(other),
        }
    }
}

/// Splits a statement into words with the quotes removed. `None` for an
/// unterminated quote.
fn split(statement: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut open = false;
    let mut chars = statement.chars();
    while let Some(ch) = chars.next() {
        match ch {
            ' ' | '\t' => {
                if open {
                    words.push(std::mem::take(&mut current));
                    open = false;
                }
            }
            '\'' | '"' => {
                open = true;
                read_quoted(&mut chars, &mut current, ch)?;
            }
            '\\' => {
                open = true;
                match chars.next()? {
                    'n' => current.push('\n'),
                    't' => current.push('\t'),
                    other => current.push(other),
                }
            }
            other => {
                open = true;
                current.push(other);
            }
        }
    }
    if open {
        words.push(current);
    }
    Some(words)
}

/// The options of one `complete` statement.
#[derive(Debug, Default)]
struct Options {
    program: Option<String>,
    flags: Vec<String>,
    description: Option<String>,
    arguments: Option<String>,
    condition: Option<String>,
    force_files: bool,
}

/// The options that take a value.
const VALUE_OPTIONS: &[&str] = &[
    "-c",
    "--command",
    "-s",
    "--short-option",
    "-o",
    "--old-option",
    "-l",
    "--long-option",
    "-d",
    "--description",
    "-a",
    "--arguments",
    "-n",
    "--condition",
    "-w",
    "--wraps",
    "-p",
    "--path",
    "-C",
    "--do-complete",
    "-W",
    "--wraps-as",
];

/// The options that take no value.
const SWITCHES: &[&str] = &[
    "-F",
    "--force-files",
    "-f",
    "--no-files",
    "-r",
    "--require-parameter",
    "-x",
    "--exclusive",
    "-k",
    "--keep-order",
];

impl Options {
    /// Stores the value of an option that the import uses; the value of any
    /// other option of [`VALUE_OPTIONS`] is dropped.
    fn store(&mut self, name: &str, value: String) {
        match name {
            "-c" | "--command" => self.program = Some(value),
            "-s" | "--short-option" | "-o" | "--old-option" => {
                self.flags.push(format!("-{value}"));
            }
            "-l" | "--long-option" => self.flags.push(format!("--{value}")),
            "-d" | "--description" => self.description = Some(value),
            "-a" | "--arguments" => self.arguments = Some(value),
            "-n" | "--condition" => self.condition = Some(value),
            _ => {}
        }
    }
}

/// Reads the options of the complete command in the fish format.
fn read_options(words: &[String]) -> Option<Options> {
    let mut options = Options::default();
    let mut remaining = words.iter();
    while let Some(word) = remaining.next() {
        let name = word.as_str();
        if SWITCHES.contains(&name) {
            options.force_files |= matches!(name, "-F" | "--force-files");
        } else if VALUE_OPTIONS.contains(&name) {
            options.store(name, remaining.next()?.clone());
        } else {
            return None;
        }
    }
    Some(options)
}

/// Where the rules of a statement apply, read from its condition.
fn read_condition(condition: Option<&str>) -> Option<(bool, Vec<String>)> {
    let Some(condition) = condition else {
        return Some((false, Vec::new()));
    };
    let words: Vec<&str> = condition.split_whitespace().collect();
    match words.as_slice() {
        ["__fish_use_subcommand"] => Some((true, Vec::new())),
        ["__fish_seen_subcommand_from", subcommands @ ..] if !subcommands.is_empty() => Some((
            false,
            subcommands.iter().map(|word| (*word).to_owned()).collect(),
        )),
        _ => None,
    }
}

/// The rules of one statement, or `None` when it is not imported.
fn read_statement(words: &[String]) -> Option<Vec<Rule>> {
    let options = read_options(words)?;
    let program = options.program.clone()?;
    if options
        .arguments
        .as_deref()
        .is_some_and(|arguments| arguments.contains(['(', '$']))
    {
        return None;
    }
    let (first_only, subcommands) = read_condition(options.condition.as_deref())?;
    let scopes: Vec<Option<String>> = if subcommands.is_empty() {
        vec![None]
    } else {
        subcommands.into_iter().map(Some).collect()
    };
    let mut rules = Vec::new();
    for scope in &scopes {
        let rule = |kind: Kind, description: Option<String>| Rule {
            program: program.clone(),
            subcommand: scope.clone(),
            first_only,
            kind,
            description,
        };
        for flag in &options.flags {
            rules.push(rule(Kind::Flag(flag.clone()), options.description.clone()));
        }
        if options.flags.is_empty()
            && let Some(arguments) = &options.arguments
        {
            let normalized = arguments.replace("\\t", "\t");
            for entry in normalized
                .split([' ', '\n'])
                .filter(|entry| !entry.is_empty())
            {
                let (word, description) = match entry.split_once('\t') {
                    Some((word, description)) => (word, Some(description.to_owned())),
                    None => (entry, options.description.clone()),
                };
                rules.push(rule(
                    Kind::Source(Source::Words(vec![word.to_owned()])),
                    description,
                ));
            }
        }
        if options.force_files {
            rules.push(rule(Kind::Source(Source::Files), None));
        }
    }
    (!rules.is_empty()).then_some(rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the flags of the imported rules.
    fn flags_of(imported: &Imported) -> Vec<String> {
        imported
            .rules
            .iter()
            .filter_map(|rule| match &rule.kind {
                Kind::Flag(flag) => Some(flag.clone()),
                Kind::Source(_) => None,
            })
            .collect()
    }

    /// Covers the case: flags and descriptions are imported.
    #[test]
    fn flags_and_descriptions_are_imported() {
        let imported = parse("complete -c git -s v -l version -d 'Print the version'\n");
        assert_eq!(imported.skipped, 0);
        assert_eq!(flags_of(&imported), ["-v", "--version"]);
        assert!(imported.rules.iter().all(|rule| rule.program == "git"
            && rule.description.as_deref() == Some("Print the version")
            && rule.subcommand.is_none()
            && !rule.first_only));
    }

    /// Covers the case: subcommand words are imported with their scope.
    #[test]
    fn subcommand_words_are_imported_with_their_scope() {
        let text = "# comment\ncomplete -f -c git -n '__fish_use_subcommand' -a 'status commit' -d 'A command'\ncomplete -c git -n '__fish_seen_subcommand_from checkout switch' -l detach\n";
        let imported = parse(text);
        assert_eq!(imported.skipped, 0);
        let words: Vec<(&str, bool)> = imported
            .rules
            .iter()
            .filter_map(|rule| match &rule.kind {
                Kind::Source(Source::Words(words)) => Some((words[0].as_str(), rule.first_only)),
                _ => None,
            })
            .collect();
        assert_eq!(words, [("status", true), ("commit", true)]);
        let scoped: Vec<Option<&str>> = imported
            .rules
            .iter()
            .filter(|rule| matches!(rule.kind, Kind::Flag(_)))
            .map(|rule| rule.subcommand.as_deref())
            .collect();
        assert_eq!(scoped, [Some("checkout"), Some("switch")]);
    }

    /// Covers the case: a word and its description are split at the tab.
    #[test]
    fn a_word_and_its_description_are_split_at_the_tab() {
        let imported = parse("complete -c tool -a 'run\\tStart'\n");
        assert_eq!(imported.rules.len(), 1);
        assert_eq!(imported.rules[0].description.as_deref(), Some("Start"));
    }

    /// Covers the case: statements that need a command are skipped.
    #[test]
    fn statements_that_need_a_command_are_skipped() {
        let text = "complete -c git -a '(__fish_git_branches)'\ncomplete -c git -n 'not __fish_seen_subcommand_from a' -l x\ncomplete -c git -e\ncomplete -c git -s q\nset x 1\n";
        let imported = parse(text);
        assert_eq!(imported.skipped, 3);
        assert_eq!(flags_of(&imported), ["-q"]);
    }

    /// Covers the case: continued lines are joined and forced files are a source.
    #[test]
    fn continued_lines_are_joined_and_forced_files_are_a_source() {
        let imported = parse("complete -c cp \\\n  -F \\\n  -l target\n");
        assert_eq!(imported.skipped, 0);
        assert_eq!(imported.rules.len(), 2);
        assert!(
            imported
                .rules
                .iter()
                .any(|rule| matches!(rule.kind, Kind::Source(Source::Files)))
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
