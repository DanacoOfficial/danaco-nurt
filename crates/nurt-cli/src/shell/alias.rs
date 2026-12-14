// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::alias
// Responsibility:   Aliases of the interactive shell: declaration, listing and expansion.
// Dependencies:     scan
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Aliases of the interactive shell.
//!
//! An alias names a piece of program text. When the first word of a stage of
//! a line is an alias, the word is replaced by its text before the line goes to
//! the engine: with `alias ll "list -l"` the line `ll "/srv"` becomes
//! `list -l "/srv"`. An alias is expanded once in a chain, so `alias ls "ls -F"`
//! names the program `ls` and does not loop.

use std::collections::BTreeMap;

use super::scan::{self, stage_starts};

/// Largest number of aliases applied one after another to one stage.
const MAX_CHAIN: usize = 16;

/// The aliases of a session, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Aliases {
    table: BTreeMap<String, String>,
}

/// Whether `name` can be an alias: letters, digits and `_ - . + :`, not empty
/// and not starting with a dash.
#[must_use]
pub fn is_alias_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.' | '+' | ':'))
}

impl Aliases {
    /// Creates an empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Defines or replaces the alias `name`.
    ///
    /// # Errors
    ///
    /// Returns the reason when the name is not a valid alias name or the text
    /// is empty.
    pub fn define(&mut self, name: &str, text: &str) -> Result<(), String> {
        if !is_alias_name(name) {
            return Err(format!(
                "`{name}` is not an alias name; use letters, digits and `_ - . + :`"
            ));
        }
        let text = text.trim();
        if text.is_empty() {
            return Err(format!("alias `{name}` has no text"));
        }
        self.table.insert(name.to_owned(), text.to_owned());
        Ok(())
    }

    /// Removes the alias `name`; returns whether it existed.
    pub fn remove(&mut self, name: &str) -> bool {
        self.table.remove(name).is_some()
    }

    /// Removes every alias.
    pub fn clear(&mut self) {
        self.table.clear();
    }

    /// The text of the alias `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.table.get(name).map(String::as_str)
    }

    /// Whether no alias is defined.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    /// Names of the aliases, sorted.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.table.keys().map(String::as_str)
    }

    /// The declarations of all aliases, one `alias name = "text"` per line,
    /// sorted by name. Reading them back in a session defines the same
    /// aliases.
    #[must_use]
    pub fn listing(&self) -> String {
        self.table
            .iter()
            .map(|(name, text)| format!("alias {name} = {}", scan::quote(text)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Replaces the aliased first word of every stage of `line`.
    #[must_use]
    pub fn expand(&self, line: &str) -> String {
        if self.table.is_empty() {
            return line.to_owned();
        }
        self.expand_chain(line, &mut Vec::new())
    }

    /// Expands the aliases of the text in the chain.
    fn expand_chain(&self, text: &str, seen: &mut Vec<String>) -> String {
        let starts = stage_starts(text);
        let mut result = String::with_capacity(text.len());
        let mut last = 0;
        for (index, start) in starts.iter().enumerate() {
            let end = starts.get(index + 1).map_or(text.len(), |next| next - 2);
            result.push_str(&text[last..*start]);
            result.push_str(&self.expand_stage(&text[*start..end], seen));
            last = end;
        }
        result.push_str(&text[last..]);
        result
    }

    /// Expands the alias of the stage.
    fn expand_stage(&self, stage: &str, seen: &mut Vec<String>) -> String {
        let body = stage.trim_start();
        let lead = &stage[..stage.len() - body.len()];
        let word_end = body
            .find(|ch: char| ch.is_whitespace() || matches!(ch, '"' | '(' | '[' | '{'))
            .unwrap_or(body.len());
        let word = &body[..word_end];
        let Some(text) = self.get(word) else {
            return stage.to_owned();
        };
        if seen.iter().any(|name| name == word) || seen.len() >= MAX_CHAIN {
            return stage.to_owned();
        }
        seen.push(word.to_owned());
        let replaced = format!("{text}{}", &body[word_end..]);
        let expanded = self.expand_chain(&replaced, seen);
        seen.pop();
        format!("{lead}{expanded}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds the table of the default aliases.
    fn table() -> Aliases {
        let mut aliases = Aliases::new();
        aliases.define("ll", "list -l").unwrap();
        aliases.define("gs", "git.status").unwrap();
        aliases
    }

    /// Covers the case: first word of every stage is replaced.
    #[test]
    fn first_word_of_every_stage_is_replaced() {
        let aliases = table();
        assert_eq!(aliases.expand("ll \"/srv\""), "list -l \"/srv\"");
        assert_eq!(
            aliases.expand("find \"/a\" |> ll"),
            "find \"/a\" |> list -l"
        );
        assert_eq!(aliases.expand("  gs"), "  git.status");
    }

    /// Covers the case: only the first word and only outside text is replaced.
    #[test]
    fn only_the_first_word_and_only_outside_text_is_replaced() {
        let aliases = table();
        assert_eq!(
            aliases.expand("write \"/a\" text: \"ll\""),
            "write \"/a\" text: \"ll\""
        );
        assert_eq!(aliases.expand("find ll"), "find ll");
        assert_eq!(aliases.expand("llx"), "llx");
    }

    /// Covers the case: an alias of its own name expands once.
    #[test]
    fn an_alias_of_its_own_name_expands_once() {
        let mut aliases = Aliases::new();
        aliases.define("list", "list -a").unwrap();
        assert_eq!(aliases.expand("list \"/x\""), "list -a \"/x\"");
    }

    /// Covers the case: aliases chain to other aliases.
    #[test]
    fn aliases_chain_to_other_aliases() {
        let mut aliases = table();
        aliases.define("la", "ll -a").unwrap();
        assert_eq!(aliases.expand("la"), "list -l -a");
    }

    /// Covers the case: cycles end.
    #[test]
    fn cycles_end() {
        let mut aliases = Aliases::new();
        aliases.define("a", "b").unwrap();
        aliases.define("b", "a").unwrap();
        assert_eq!(aliases.expand("a x"), "a x");
    }

    /// Covers the case: invalid declarations are refused.
    #[test]
    fn invalid_declarations_are_refused() {
        let mut aliases = Aliases::new();
        assert!(aliases.define("", "x").is_err());
        assert!(aliases.define("a b", "x").is_err());
        assert!(aliases.define("-x", "x").is_err());
        assert!(aliases.define("ok", "  ").is_err());
        assert!(aliases.is_empty());
    }

    /// Covers the case: listing reads back as the same table.
    #[test]
    fn listing_reads_back_as_the_same_table() {
        let mut aliases = table();
        aliases.define("say", "write \"/t\" text: \"a\"").unwrap();
        let listing = aliases.listing();
        assert_eq!(
            listing,
            "alias gs = \"git.status\"\nalias ll = \"list -l\"\nalias say = \"write \\\"/t\\\" text: \\\"a\\\"\""
        );
        assert!(aliases.remove("ll"));
        assert!(!aliases.remove("ll"));
        aliases.clear();
        assert!(aliases.is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
