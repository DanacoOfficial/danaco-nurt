// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-text::template
// Responsibility:   Replacement templates for regular expression substitutions.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Replacement templates for regular expression substitutions.
//!
//! A template is the replacement text of `replace … with:` when the pattern is a
//! regular expression. It references capture groups of the pattern:
//!
//! | Form | Meaning |
//! |---|---|
//! | `$1`, `$12` | group by number; all following digits belong to the number |
//! | `${1}` | group by number, delimited from following digits |
//! | `${name}` | group by name |
//! | `$0`, `${0}` | the whole match |
//! | `$$` | a literal `$` |
//!
//! Any other `$` is an error, except in a pattern without groups, where it is a
//! literal `$` (`${HOME}`). A template is checked against the groups of its
//! pattern once, before any match is replaced; a reference to a missing group
//! is an error with its position. [`Template::literal`] disables the syntax.

use std::error::Error;
use std::fmt;

use nurt_contracts::error::ErrorCode;

/// Capture groups of a pattern that a template may reference.
///
/// The default value describes a pattern without groups, where only the whole
/// match (`$0`) exists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Groups {
    count: usize,
    names: Vec<(String, usize)>,
}

impl Groups {
    /// Groups described by the capture names of a compiled pattern.
    ///
    /// The iterator yields one item per group, starting with group 0 (the
    /// whole match); unnamed groups yield `None`. This is the form returned by
    /// `capture_names` of `regex::Regex` and `fancy_regex::Regex`.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_text::template::Groups;
    ///
    /// let regex = regex::Regex::new(r"(?<key>\w+)=(\d+)").unwrap();
    /// let groups = Groups::from_names(regex.capture_names());
    /// assert_eq!(groups.count(), 2);
    /// assert_eq!(groups.index_of("key"), Some(1));
    /// ```
    ///
    /// The example reads the groups of a regular expression with one named and one numbered group.
    pub fn from_names<'a, I>(names: I) -> Self
    where
        I: IntoIterator<Item = Option<&'a str>>,
    {
        let mut groups = Self::default();
        for (index, name) in names.into_iter().enumerate().skip(1) {
            groups.count = index;
            if let Some(name) = name {
                groups.names.push((name.to_owned(), index));
            }
        }
        groups
    }

    /// Number of groups, without group 0.
    #[must_use]
    pub fn count(&self) -> usize {
        self.count
    }

    /// Number of the group with the name.
    #[must_use]
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.names
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, index)| *index)
    }

    /// Returns the names of the named groups.
    fn names(&self) -> Vec<String> {
        self.names.iter().map(|(name, _)| name.clone()).collect()
    }
}

/// Text of the capture groups of one match.
pub trait CaptureSource {
    /// Text of the group with the number, `None` when the group did not
    /// participate in the match.
    fn group(&self, index: usize) -> Option<&str>;
}

impl CaptureSource for regex::Captures<'_> {
    /// Returns the text of the group, or `None` when the group is absent from the match.
    fn group(&self, index: usize) -> Option<&str> {
        self.get(index).map(|found| found.as_str())
    }
}

impl CaptureSource for fancy_regex::Captures<'_, str> {
    /// Returns the text of the group, or `None` when the group is absent from the match.
    fn group(&self, index: usize) -> Option<&str> {
        self.get(index).map(|found| found.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    Group(usize),
}

/// Parsed replacement template.
///
/// # Examples
///
/// ```
/// use nurt_text::template::{Groups, Template};
///
/// let regex = regex::Regex::new(r"(\w+)@(?<host>\w+)").unwrap();
/// let template = Template::parse("${host}: $1 ($$)", &Groups::from_names(regex.capture_names()))?;
/// let captures = regex.captures("ann@example").unwrap();
/// let mut out = String::new();
/// template.expand_into(&captures, &mut out);
/// assert_eq!(out, "example: ann ($)");
/// # Ok::<(), nurt_text::template::TemplateError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    parts: Vec<Part>,
}

impl Template {
    /// Parses a template and checks every reference against the groups.
    ///
    /// # Errors
    ///
    /// Returns a [`TemplateError`] with the position of the first `$` that
    /// starts no valid reference or references a group that does not exist.
    pub fn parse(source: &str, groups: &Groups) -> Result<Self, TemplateError> {
        let mut parser = Parser {
            source,
            groups,
            parts: Vec::new(),
            text: String::new(),
        };
        parser.run()?;
        Ok(parser.finish())
    }

    /// Template that inserts the text as it is, without references.
    #[must_use]
    pub fn literal(text: &str) -> Self {
        let parts = if text.is_empty() {
            Vec::new()
        } else {
            vec![Part::Text(text.to_owned())]
        };
        Self { parts }
    }

    /// Whether the template contains no group references.
    #[must_use]
    pub fn is_literal(&self) -> bool {
        self.parts.iter().all(|part| matches!(part, Part::Text(_)))
    }

    /// Appends the expansion of the template for one match.
    ///
    /// A group that did not participate in the match expands to nothing.
    pub fn expand_into<C>(&self, captures: &C, out: &mut String)
    where
        C: CaptureSource + ?Sized,
    {
        for part in &self.parts {
            match part {
                Part::Text(text) => out.push_str(text),
                Part::Group(index) => out.push_str(captures.group(*index).unwrap_or_default()),
            }
        }
    }
}

struct Parser<'a> {
    source: &'a str,
    groups: &'a Groups,
    parts: Vec<Part>,
    text: String,
}

impl Parser<'_> {
    /// Splits the source into text and group references, or fails at the first invalid `$`.
    fn run(&mut self) -> Result<(), TemplateError> {
        let mut rest = self.source;
        while let Some(dollar) = rest.find('$') {
            self.text.push_str(&rest[..dollar]);
            let offset = self.source.len() - rest.len() + dollar;
            let after = &rest[dollar + 1..];
            let consumed = match self.reference(offset, after) {
                Ok(consumed) => consumed,
                // Without groups a `$` that numbers no group, such as `${HOME}`, is literal.
                Err(error)
                    if self.groups.count() == 0
                        && !matches!(error.kind, TemplateErrorKind::MissingGroup { .. }) =>
                {
                    self.text.push('$');
                    0
                }
                Err(error) => return Err(error),
            };
            rest = &after[consumed..];
        }
        self.text.push_str(rest);
        Ok(())
    }

    /// Reads the reference that follows a `$` and returns the number of bytes
    /// it occupies after the `$`.
    fn reference(&mut self, offset: usize, after: &str) -> Result<usize, TemplateError> {
        if after.starts_with('$') {
            self.text.push('$');
            return Ok(1);
        }
        if let Some(inner) = after.strip_prefix('{') {
            let close = inner
                .find('}')
                .ok_or_else(|| self.error(TemplateErrorKind::Unclosed, offset))?;
            self.group(&inner[..close], offset)?;
            return Ok(close + 2);
        }
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return Err(self.error(TemplateErrorKind::LoneDollar, offset));
        }
        self.group(&after[..digits], offset)?;
        Ok(digits)
    }

    /// Adds the reference to a group to the template; `offset` is the position of the reference in the source.
    ///
    /// # Errors
    ///
    /// Returns a [`TemplateError`] when the reference is empty or invalid.
    fn group(&mut self, reference: &str, offset: usize) -> Result<(), TemplateError> {
        if reference.is_empty() {
            return Err(self.error(TemplateErrorKind::EmptyReference, offset));
        }
        let index = if reference.bytes().all(|byte| byte.is_ascii_digit()) {
            reference
                .parse::<usize>()
                .ok()
                .filter(|index| *index <= self.groups.count())
                .ok_or_else(|| {
                    let kind = TemplateErrorKind::MissingGroup {
                        reference: reference.to_owned(),
                        count: self.groups.count(),
                    };
                    self.error(kind, offset)
                })?
        } else {
            self.groups.index_of(reference).ok_or_else(|| {
                let kind = TemplateErrorKind::UnknownName {
                    name: reference.to_owned(),
                    names: self.groups.names(),
                };
                self.error(kind, offset)
            })?
        };
        if !self.text.is_empty() {
            self.parts.push(Part::Text(std::mem::take(&mut self.text)));
        }
        self.parts.push(Part::Group(index));
        Ok(())
    }

    /// Returns the error of the kind at the byte offset, with the column counted in characters from 1.
    fn error(&self, kind: TemplateErrorKind, offset: usize) -> TemplateError {
        let column = self.source[..offset].chars().count() + 1;
        TemplateError {
            kind,
            offset,
            column,
        }
    }

    /// Returns the template, with the remaining text as its last part.
    fn finish(mut self) -> Template {
        if !self.text.is_empty() {
            self.parts.push(Part::Text(self.text));
        }
        Template { parts: self.parts }
    }
}

/// Problem found in a replacement template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateErrorKind {
    /// A `$` that starts no reference.
    LoneDollar,
    /// A `${` without the closing `}`.
    Unclosed,
    /// The reference `${}`.
    EmptyReference,
    /// A group number above the number of groups.
    MissingGroup {
        /// Number as written in the template.
        reference: String,
        /// Number of groups of the pattern.
        count: usize,
    },
    /// A group name that the pattern does not define.
    UnknownName {
        /// Name as written in the template.
        name: String,
        /// Names the pattern defines.
        names: Vec<String>,
    },
}

/// Invalid replacement template, with the position of the offending `$`.
///
/// Maps to the error code `E_REGEX`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateError {
    kind: TemplateErrorKind,
    offset: usize,
    column: usize,
}

impl TemplateError {
    /// The problem.
    #[must_use]
    pub fn kind(&self) -> &TemplateErrorKind {
        &self.kind
    }

    /// Byte offset of the `$` in the template.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Column of the `$` in the template, from 1, in Unicode scalar values.
    #[must_use]
    pub fn column(&self) -> usize {
        self.column
    }

    /// Error code: `E_REGEX`.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        ErrorCode::Regex
    }
}

impl fmt::Display for TemplateError {
    /// Writes the message of the error with the column in the template.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let column = self.column;
        match &self.kind {
            TemplateErrorKind::LoneDollar => write!(
                f,
                "`$` at column {column} starts no group reference; write `$$` for a literal dollar sign"
            ),
            TemplateErrorKind::Unclosed => {
                write!(f, "`${{` at column {column} is not closed; add `}}`")
            }
            TemplateErrorKind::EmptyReference => write!(
                f,
                "`${{}}` at column {column} names no group; give a group number or name"
            ),
            TemplateErrorKind::MissingGroup { reference, count } => {
                write!(f, "group {reference} at column {column} does not exist; ")?;
                match count {
                    0 => f.write_str("the pattern has no groups"),
                    1 => f.write_str("the pattern has 1 group"),
                    _ => write!(f, "the pattern has groups 1 to {count}"),
                }
            }
            TemplateErrorKind::UnknownName { name, names } => {
                write!(f, "group `{name}` at column {column} does not exist; ")?;
                if names.is_empty() {
                    f.write_str("the pattern has no named groups")
                } else {
                    write!(f, "known names: {}", names.join(", "))
                }
            }
        }
    }
}

impl Error for TemplateError {}

#[cfg(test)]
#[path = "tests/template.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
