// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::expand::builder
// Responsibility:   Assembly of the fields of an expanded word and word splitting.
// Dependencies:     pattern
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Assembly of the fields of an expanded word and word splitting.

use crate::pattern::{escape, has_wildcard};

/// A part of a field. Quoted text is not split and its wildcards are literal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Piece {
    pub(super) text: String,
    pub(super) quoted: bool,
}

/// A field under construction or complete.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Field {
    pub(super) pieces: Vec<Piece>,
    /// Whether the field exists even when its text is empty, as `""` does.
    pub(super) exists: bool,
}

impl Field {
    /// Returns the text of the field.
    pub(super) fn text(&self) -> String {
        self.pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect()
    }

    /// Returns the field as a pattern: the wildcards of quoted text are quoted.
    pub(super) fn pattern(&self) -> String {
        self.pieces
            .iter()
            .map(|piece| {
                if piece.quoted {
                    escape(&piece.text)
                } else {
                    piece.text.clone()
                }
            })
            .collect()
    }

    /// Returns the field as the replacement of `${name/pattern/replacement}`:
    /// a quoted `&` or backslash is escaped, so that it stays literal.
    pub(super) fn replacement(&self) -> String {
        self.pieces
            .iter()
            .map(|piece| {
                if piece.quoted {
                    piece.text.replace('\\', "\\\\").replace('&', "\\&")
                } else {
                    piece.text.clone()
                }
            })
            .collect()
    }

    /// Returns the field as a regular expression: quoted text matches itself.
    pub(super) fn regex(&self) -> String {
        self.pieces
            .iter()
            .map(|piece| {
                if piece.quoted {
                    regex::escape(&piece.text)
                } else {
                    piece.text.clone()
                }
            })
            .collect()
    }

    /// Returns whether an unquoted part of the field contains a wildcard; a
    /// bracket expression counts when its brackets stand in different parts, as
    /// in `[${set}]`.
    pub(super) fn has_wildcard(&self, extglob: bool) -> bool {
        has_wildcard(&self.pattern(), extglob)
    }
}

/// The result of splitting text at the characters of `IFS`.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Split {
    pub(super) words: Vec<String>,
    /// The text begins with a delimiter that is white space.
    pub(super) leading_space: bool,
    /// The text ends with a delimiter.
    pub(super) trailing: bool,
}

/// Splits `text` as POSIX describes: white space in `IFS` collapses and every
/// other character of `IFS` delimits one field.
pub(super) fn split_ifs(text: &str, ifs: &str) -> Split {
    let is_space = |c: char| matches!(c, ' ' | '\t' | '\n') && ifs.contains(c);
    let is_other = |c: char| ifs.contains(c) && !matches!(c, ' ' | '\t' | '\n');
    let mut words = Vec::new();
    let mut current = String::new();
    let mut have = false;
    let mut closed_by_space = false;
    let mut leading_space = false;
    let mut trailing = false;
    for (index, c) in text.chars().enumerate() {
        if index == 0 {
            leading_space = is_space(c);
        }
        if is_space(c) {
            if have {
                words.push(std::mem::take(&mut current));
                have = false;
                closed_by_space = true;
            }
            trailing = true;
        } else if is_other(c) {
            if have {
                words.push(std::mem::take(&mut current));
                have = false;
            } else if !closed_by_space {
                words.push(String::new());
            }
            closed_by_space = false;
            trailing = true;
        } else {
            current.push(c);
            have = true;
            closed_by_space = false;
            trailing = false;
        }
    }
    if have {
        words.push(current);
    }
    Split {
        words,
        leading_space,
        trailing,
    }
}

/// Collects the pieces of the fields of one word.
#[derive(Debug)]
pub(super) struct Builder {
    fields: Vec<Field>,
    current: Field,
    split: bool,
    ifs: String,
    /// Counts the lists that `"$@"` and `"${a[@]}"` produced; they make fields
    /// of their own, even when they are empty.
    pub(super) at_lists: usize,
}

impl Builder {
    /// Creates a builder. With `split` the results of expansions are split at
    /// the characters of `ifs`.
    pub(super) fn new(split: bool, ifs: String) -> Self {
        Self {
            fields: Vec::new(),
            current: Field::default(),
            split,
            ifs,
            at_lists: 0,
        }
    }

    /// Returns whether the results of expansions are split.
    pub(super) const fn splits(&self) -> bool {
        self.split
    }

    /// Appends text. Quoted text makes the field exist even when it is empty.
    pub(super) fn push_text(&mut self, text: &str, quoted: bool) {
        if quoted || !text.is_empty() {
            self.current.exists = true;
            self.current.pieces.push(Piece {
                text: text.to_owned(),
                quoted,
            });
        }
    }

    /// Makes the current field exist although it may be empty.
    pub(super) fn mark_exists(&mut self) {
        self.current.exists = true;
    }

    /// Appends the result of an expansion: split when it is unquoted.
    ///
    /// Without splitting, an unquoted result keeps its wildcards active, as
    /// the value of `$v` in `[[ $x == $v ]]` or `case`, and still makes the
    /// field exist.
    pub(super) fn push_expansion(&mut self, text: &str, quoted: bool) {
        if quoted {
            self.push_text(text, true);
        } else if !self.split {
            self.mark_exists();
            self.push_text(text, false);
        } else {
            self.add_split(text);
        }
    }

    /// Ends the current field when it exists or when `force` is set.
    pub(super) fn close_current(&mut self, force: bool) {
        if self.current.exists || force {
            self.fields.push(std::mem::take(&mut self.current));
        }
    }

    /// Appends unquoted text after splitting it at the characters of `IFS`.
    pub(super) fn add_split(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.ifs.is_empty() {
            self.push_text(text, false);
            return;
        }
        let parts = split_ifs(text, &self.ifs);
        if parts.words.is_empty() {
            self.close_current(false);
            return;
        }
        if parts.leading_space {
            self.close_current(false);
        }
        for (index, word) in parts.words.iter().enumerate() {
            if index > 0 {
                self.close_current(true);
            }
            self.push_text(word, false);
            self.current.exists = true;
        }
        if parts.trailing {
            self.close_current(true);
        }
    }

    /// Returns the fields, ending the current one.
    pub(super) fn finish(mut self) -> Vec<Field> {
        self.close_current(false);
        self.fields
    }
}

#[cfg(test)]
mod tests {
    use super::{Builder, split_ifs};

    /// Splits the text into words by the separators.
    fn split(text: &str, ifs: &str) -> Vec<String> {
        split_ifs(text, ifs).words
    }

    /// Covers the case: splits on white space.
    #[test]
    fn splits_on_white_space() {
        assert_eq!(split("  a  b ", " \t\n"), ["a", "b"]);
        assert_eq!(split("", " \t\n"), Vec::<String>::new());
        assert_eq!(split(" ", " \t\n"), Vec::<String>::new());
    }

    /// Covers the case: splits on other delimiters.
    #[test]
    fn splits_on_other_delimiters() {
        assert_eq!(split("a:b", ":"), ["a", "b"]);
        assert_eq!(split("a::b", ":"), ["a", "", "b"]);
        assert_eq!(split(":a", ":"), ["", "a"]);
        assert_eq!(split("a:", ":"), ["a"]);
        assert_eq!(split(":", ":"), [""]);
    }

    /// Covers the case: merges white space around other delimiters.
    #[test]
    fn merges_white_space_around_other_delimiters() {
        assert_eq!(split("a : b", " :"), ["a", "b"]);
        assert_eq!(split("a : : b", " :"), ["a", "", "b"]);
        assert_eq!(split("a: b", " :"), ["a", "b"]);
    }

    /// Covers the case: reports leading and trailing delimiters.
    #[test]
    fn reports_leading_and_trailing_delimiters() {
        let parts = split_ifs(" a ", " \t\n");
        assert!(parts.leading_space);
        assert!(parts.trailing);
        let parts = split_ifs("a", " \t\n");
        assert!(!parts.leading_space);
        assert!(!parts.trailing);
    }

    /// Covers the case: joins split text with the current field.
    #[test]
    fn joins_split_text_with_the_current_field() {
        let mut builder = Builder::new(true, " \t\n".to_owned());
        builder.push_text("x", false);
        builder.push_expansion("a b", false);
        builder.push_text("y", false);
        let fields = builder.finish();
        let texts: Vec<String> = fields.iter().map(|f| f.text()).collect();
        assert_eq!(texts, ["xa", "by"]);
    }

    /// Covers the case: quoted empty text makes an empty field.
    #[test]
    fn quoted_empty_text_makes_an_empty_field() {
        let mut builder = Builder::new(true, " \t\n".to_owned());
        builder.push_text("", true);
        assert_eq!(builder.finish().len(), 1);
        let mut builder = Builder::new(true, " \t\n".to_owned());
        builder.push_expansion("", false);
        assert!(builder.finish().is_empty());
    }

    /// Covers the case: quoted expansions are not split.
    #[test]
    fn quoted_expansions_are_not_split() {
        let mut builder = Builder::new(true, " \t\n".to_owned());
        builder.push_expansion("a b", true);
        let fields = builder.finish();
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].text(), "a b");
    }

    /// Covers the case: empty ifs disables splitting.
    #[test]
    fn empty_ifs_disables_splitting() {
        let mut builder = Builder::new(true, String::new());
        builder.push_expansion("a b", false);
        assert_eq!(builder.finish()[0].text(), "a b");
    }

    /// Covers the case: builds patterns with quoted wildcards escaped.
    #[test]
    fn builds_patterns_with_quoted_wildcards_escaped() {
        let mut builder = Builder::new(true, " \t\n".to_owned());
        builder.push_text("a*", true);
        builder.push_text("b*", false);
        let field = builder.finish().remove(0);
        assert_eq!(field.pattern(), "a\\*b*");
        assert!(field.has_wildcard(false));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
