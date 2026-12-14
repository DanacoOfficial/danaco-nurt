// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::completion::spec
// Responsibility:   Completion specifications: what `complete` stores and how it prints them.
// Dependencies:     vars
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Completion specifications: what `complete` stores and how it prints them.

use crate::vars::table_order;

/// Key of the specification for `complete -D`.
pub(crate) const DEFAULT_KEY: &str = "_DefaultCmD_";
/// Key of the specification for `complete -E`.
pub(crate) const EMPTY_KEY: &str = "_EmptycmD_";
/// Key of the specification for `complete -I`.
pub(crate) const INITIAL_KEY: &str = "_InitialWorD_";

/// Number of buckets of the table of specifications in bash.
const TABLE_BUCKETS: usize = 512;

/// The options of `-o`, in the order in which bash prints them.
pub(crate) const OPTIONS: [&str; 8] = [
    "bashdefault",
    "default",
    "dirnames",
    "filenames",
    "noquote",
    "nosort",
    "nospace",
    "plusdirs",
];

/// The actions in the order of bash: the name and the short option, if any.
pub(crate) const ACTIONS: [(&str, Option<char>); 24] = [
    ("alias", Some('a')),
    ("arrayvar", None),
    ("binding", None),
    ("builtin", Some('b')),
    ("command", Some('c')),
    ("directory", Some('d')),
    ("disabled", None),
    ("enabled", None),
    ("export", Some('e')),
    ("file", Some('f')),
    ("function", None),
    ("group", Some('g')),
    ("helptopic", None),
    ("hostname", None),
    ("job", Some('j')),
    ("keyword", Some('k')),
    ("running", None),
    ("service", Some('s')),
    ("setopt", None),
    ("shopt", None),
    ("signal", None),
    ("stopped", None),
    ("user", Some('u')),
    ("variable", Some('v')),
];

/// Returns the bit of an action by its name.
pub(crate) fn action_bit(name: &str) -> Option<u32> {
    ACTIONS
        .iter()
        .position(|(action, _)| *action == name)
        .map(|index| 1 << index)
}

/// Returns the bit of an action by its short option.
pub(crate) fn short_action_bit(letter: char) -> Option<u32> {
    ACTIONS
        .iter()
        .position(|(_, short)| *short == Some(letter))
        .map(|index| 1 << index)
}

/// Returns the bit of a completion option by its name.
pub(crate) fn option_bit(name: &str) -> Option<u32> {
    OPTIONS
        .iter()
        .position(|option| *option == name)
        .map(|index| 1 << index)
}

/// Returns whether the completion option `name` is set in `options`.
pub(crate) fn has_option(options: u32, name: &str) -> bool {
    option_bit(name).is_some_and(|bit| options & bit != 0)
}

/// One completion specification.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CompSpec {
    /// The actions of `-a`, `-b`, ... and `-A`, as bits of [`ACTIONS`].
    pub(crate) actions: u32,
    /// The options of `-o`, as bits of [`OPTIONS`].
    pub(crate) options: u32,
    /// The pattern of `-G`.
    pub(crate) glob: Option<String>,
    /// The list of `-W`.
    pub(crate) words: Option<String>,
    /// The function of `-F`.
    pub(crate) function: Option<String>,
    /// The command of `-C`.
    pub(crate) command: Option<String>,
    /// The filter of `-X`.
    pub(crate) filter: Option<String>,
    /// The prefix of `-P`.
    pub(crate) prefix: Option<String>,
    /// The suffix of `-S`.
    pub(crate) suffix: Option<String>,
}

/// Quotes text in single quotes.
pub(crate) fn single_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Returns whether a word needs quotes to be read back as one word, by the
/// rule of bash for the names that `complete -p` prints.
fn contains_metas(text: &str) -> bool {
    if text.is_empty() {
        return true;
    }
    if text.starts_with('~') || text.starts_with('#') {
        return true;
    }
    text.chars().any(|c| {
        matches!(
            c,
            ' ' | '\t'
                | '\n'
                | '\''
                | '"'
                | '\\'
                | '|'
                | '&'
                | ';'
                | '('
                | ')'
                | '<'
                | '>'
                | '!'
                | '{'
                | '}'
                | '*'
                | '['
                | '?'
                | ']'
                | '^'
                | '$'
                | '`'
        )
    })
}

impl CompSpec {
    /// Returns the line that `complete -p` prints for the specification of
    /// `key`.
    pub(crate) fn print(&self, key: &str) -> String {
        let mut line = String::from("complete");
        for (index, name) in OPTIONS.iter().enumerate() {
            if self.options & (1 << index) != 0 {
                line.push_str(&format!(" -o {name}"));
            }
        }
        for (index, (_, short)) in ACTIONS.iter().enumerate() {
            if let Some(letter) = short
                && self.actions & (1 << index) != 0
            {
                line.push_str(&format!(" -{letter}"));
            }
        }
        for (index, (name, short)) in ACTIONS.iter().enumerate() {
            if short.is_none() && self.actions & (1 << index) != 0 {
                line.push_str(&format!(" -A {name}"));
            }
        }
        let quoted = [
            ("-G", &self.glob),
            ("-W", &self.words),
            ("-P", &self.prefix),
            ("-S", &self.suffix),
            ("-X", &self.filter),
            ("-C", &self.command),
        ];
        for (flag, value) in quoted {
            if let Some(text) = value {
                line.push_str(&format!(" {flag} {}", single_quote(text)));
            }
        }
        if let Some(function) = &self.function {
            line.push_str(&format!(" -F {function}"));
        }
        match key {
            DEFAULT_KEY => line.push_str(" -D"),
            EMPTY_KEY => line.push_str(" -E"),
            INITIAL_KEY => line.push_str(" -I"),
            name if contains_metas(name) => {
                line.push(' ');
                line.push_str(&single_quote(name));
            }
            name => {
                line.push(' ');
                line.push_str(name);
            }
        }
        line.push('\n');
        line
    }
}

/// The table of specifications, kept in order of insertion; it is listed in the
/// order of the hash table of bash.
#[derive(Debug, Clone, Default)]
pub(crate) struct CompTable {
    entries: Vec<(String, CompSpec)>,
}

impl CompTable {
    /// Returns the specification of `key`.
    pub(crate) fn get(&self, key: &str) -> Option<&CompSpec> {
        self.entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, spec)| spec)
    }

    /// Returns the specification of `key` for change.
    pub(crate) fn get_mut(&mut self, key: &str) -> Option<&mut CompSpec> {
        self.entries
            .iter_mut()
            .find(|(name, _)| name == key)
            .map(|(_, spec)| spec)
    }

    /// Stores a specification, in place of an existing one.
    pub(crate) fn insert(&mut self, key: &str, spec: CompSpec) {
        match self.get_mut(key) {
            Some(existing) => *existing = spec,
            None => self.entries.push((key.to_owned(), spec)),
        }
    }

    /// Removes the specification of `key`; returns whether there was one.
    pub(crate) fn remove(&mut self, key: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|(name, _)| name != key);
        self.entries.len() != before
    }

    /// Removes all specifications.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    /// Returns the keys in the order in which bash lists them.
    pub(crate) fn ordered_keys(&self) -> Vec<String> {
        let keys: Vec<&str> = self.entries.iter().map(|(name, _)| name.as_str()).collect();
        table_order(&keys, TABLE_BUCKETS)
            .into_iter()
            .filter_map(|index| self.entries.get(index).map(|entry| entry.0.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{CompSpec, DEFAULT_KEY, action_bit, option_bit, short_action_bit};

    /// Covers the case: prints in the order of bash.
    #[test]
    fn prints_in_the_order_of_bash() {
        let spec = CompSpec {
            actions: short_action_bit('a').unwrap_or(0) | action_bit("shopt").unwrap_or(0),
            options: option_bit("nospace").unwrap_or(0) | option_bit("filenames").unwrap_or(0),
            words: Some("a b".to_owned()),
            function: Some("fn".to_owned()),
            ..CompSpec::default()
        };
        assert_eq!(
            spec.print("foo"),
            "complete -o filenames -o nospace -a -A shopt -W 'a b' -F fn foo\n"
        );
        assert_eq!(CompSpec::default().print(DEFAULT_KEY), "complete -D\n");
    }

    /// Covers the case: quotes names with metacharacters.
    #[test]
    fn quotes_names_with_metacharacters() {
        let spec = CompSpec::default();
        assert_eq!(spec.print("a b"), "complete 'a b'\n");
        assert_eq!(spec.print("a=b"), "complete a=b\n");
        assert_eq!(spec.print("#x"), "complete '#x'\n");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
