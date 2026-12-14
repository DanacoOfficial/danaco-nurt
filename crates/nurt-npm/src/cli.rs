// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm::cli
// Responsibility:   The command line of npm and npx: the command, its arguments and the options.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command line.
//!
//! An option is `--key=value`, `--key value` for the options that take a
//! value, `--key` (the value `true`) or `--no-key` (the value `false`).
//! Short options are mapped to their long names (`-D` is `--save-dev`, `-g`
//! is `--global`). After `--` every word is an argument of the script or
//! program; npx passes every word after the program to the program.

/// Options that take a value.
const VALUED: [&str; 17] = [
    "registry",
    "cache",
    "prefix",
    "omit",
    "include",
    "depth",
    "tag",
    "loglevel",
    "script-shell",
    "userconfig",
    "package",
    "message",
    "preid",
    "location",
    "call",
    "workspace",
    "pack-destination",
];

/// The parsed command line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    /// The command, empty when none was given.
    pub command: String,
    /// The arguments.
    pub args: Vec<String>,
    /// The options as pairs key and value.
    pub options: Vec<(String, String)>,
    /// The words after `--`, or after the first argument of `run` and `exec`.
    pub rest: Vec<String>,
}

impl Line {
    /// The arguments after the first.
    #[must_use]
    pub fn tail(&self) -> &[String] {
        self.args.get(1..).unwrap_or_default()
    }

    /// The value of the option `key`.
    #[must_use]
    pub fn option(&self, key: &str) -> Option<&str> {
        self.options
            .iter()
            .rev()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// Whether the option `key` is on.
    #[must_use]
    pub fn flag(&self, key: &str) -> bool {
        self.option(key)
            .is_some_and(|value| value.is_empty() || value == "true")
    }
}

/// Maps the short flag letter to the name of the option and its value.
fn short(letter: char) -> Option<(&'static str, Option<&'static str>)> {
    Some(match letter {
        'D' => ("save-dev", None),
        'P' => ("save-prod", None),
        'O' => ("save-optional", None),
        'E' => ("save-exact", None),
        'g' => ("global", None),
        'y' => ("yes", None),
        'f' => ("force", None),
        'S' => ("save", None),
        's' => ("loglevel", Some("silent")),
        'q' => ("loglevel", Some("warn")),
        'd' => ("loglevel", Some("info")),
        'h' => ("help", None),
        'v' => ("version", None),
        'p' => ("package", None),
        'c' => ("call", None),
        'C' => ("prefix", None),
        'w' => ("workspace", None),
        _ => return None,
    })
}

/// Maps the abbreviations and common misspellings of a command to its canonical name.
fn canonical_command(word: &str) -> &str {
    match word {
        "i" | "in" | "ins" | "inst" | "insta" | "instal" | "isnt" | "isntall" | "add" => "install",
        "un" | "uninstall" | "remove" | "rm" | "r" | "unlink" => "uninstall",
        "up" | "upgrade" | "udpate" => "update",
        "run" | "rum" | "urn" | "run-script" => "run-script",
        "t" | "tst" => "test",
        "x" => "exec",
        "c" => "config",
        "ls" | "la" | "ll" | "list" => "ls",
        "info" | "show" | "v" => "view",
        "clean-install" | "ic" | "install-clean" | "isntall-clean" => "ci",
        "create" | "innit" => "init",
        "find" | "s" | "se" => "search",
        "issues" => "bugs",
        other => other,
    }
}

/// Reads the arguments of `npm`.
#[must_use]
pub fn parse(arguments: &[String]) -> Line {
    let mut line = Line::default();
    let mut words = arguments.iter().peekable();
    while let Some(word) = words.next() {
        if word == "--" {
            line.rest.extend(words.by_ref().cloned());
            break;
        }
        if let Some(long) = word.strip_prefix("--") {
            if let Some((key, value)) = long.split_once('=') {
                line.options.push((key.to_owned(), value.to_owned()));
            } else if let Some(key) = long.strip_prefix("no-") {
                line.options.push((key.to_owned(), "false".to_owned()));
            } else if VALUED.contains(&long)
                && let Some(value) = words.next_if(|next| !next.starts_with('-'))
            {
                line.options.push((long.to_owned(), value.clone()));
            } else {
                line.options.push((long.to_owned(), "true".to_owned()));
            }
            continue;
        }
        if let Some(letters) = word.strip_prefix('-')
            && !letters.is_empty()
            && letters.chars().all(|c| short(c).is_some())
        {
            for letter in letters.chars() {
                let Some((key, fixed)) = short(letter) else {
                    continue;
                };
                let value = match fixed {
                    Some(value) => value.to_owned(),
                    None if VALUED.contains(&key) => words
                        .next_if(|next| !next.starts_with('-'))
                        .cloned()
                        .unwrap_or_default(),
                    None => "true".to_owned(),
                };
                line.options.push((key.to_owned(), value));
            }
            continue;
        }
        if line.command.is_empty() {
            line.command = canonical_command(word).to_owned();
        } else {
            line.args.push(word.clone());
        }
    }
    line
}

/// Reads the arguments of `npx`: every word up to the first argument that is
/// not an option is an option of npx; the rest is the program and its arguments.
#[must_use]
pub fn parse_npx(arguments: &[String]) -> Line {
    let mut forwarded = vec!["exec".to_owned()];
    let mut words = arguments.iter();
    while let Some(word) = words.next() {
        forwarded.push(word.clone());
        if !word.starts_with('-') {
            break;
        }
        if takes_value(word)
            && let Some(value) = words.next()
        {
            forwarded.push(value.clone());
        }
    }
    let mut line = parse(&forwarded);
    line.rest.extend(words.cloned());
    line
}

/// Whether an option word of npx takes the next word as its value.
fn takes_value(word: &str) -> bool {
    if let Some(long) = word.strip_prefix("--") {
        return !long.contains('=') && VALUED.contains(&long);
    }
    word.strip_prefix('-')
        .and_then(|letters| letters.chars().last())
        .and_then(short)
        .is_some_and(|(key, fixed)| fixed.is_none() && VALUED.contains(&key))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Splits the text into words.
    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    /// Covers the case: commands options and aliases are read.
    #[test]
    fn commands_options_and_aliases_are_read() {
        let line = parse(&words(
            "i -DE left-pad --registry https://r.test/ --no-audit",
        ));
        assert_eq!(line.command, "install");
        assert_eq!(line.args, ["left-pad"]);
        assert!(line.flag("save-dev"));
        assert!(line.flag("save-exact"));
        assert_eq!(line.option("registry"), Some("https://r.test/"));
        assert_eq!(line.option("audit"), Some("false"));
    }

    /// Covers the case: run passes the words after the script.
    #[test]
    fn run_passes_the_words_after_the_script() {
        let line = parse(&words("run build extra --watch -- --x"));
        assert_eq!(line.command, "run-script");
        assert_eq!(line.args, ["build", "extra"]);
        assert!(line.flag("watch"));
        assert_eq!(line.rest, ["--x"]);
        let line = parse(&words("test -- --coverage"));
        assert_eq!(line.rest, ["--coverage"]);
    }

    /// Covers the case: npx options stop at the program.
    #[test]
    fn npx_options_stop_at_the_program() {
        let line = parse_npx(&words("--yes -p typescript tsc --version"));
        assert_eq!(line.command, "exec");
        assert!(line.flag("yes"));
        assert_eq!(line.option("package"), Some("typescript"));
        assert_eq!(line.args, ["tsc"]);
        assert_eq!(line.rest, ["--version"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
