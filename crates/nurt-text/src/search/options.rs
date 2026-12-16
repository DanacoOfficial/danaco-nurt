// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-text::search::options
// Responsibility:   Options of a search.
// Dependencies:     nurt_text::search
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Options of a search.

use super::DEFAULT_BACKTRACK_LIMIT;

/// Default number of characters after which a line is shortened.
pub const DEFAULT_MAX_LINE: usize = 500;

/// Options of a search.
///
/// The defaults are those of the `search` command: case-sensitive, no
/// context, lines shortened after [`DEFAULT_MAX_LINE`] characters, no limit
/// of hits.
///
/// # Examples
///
/// ```
/// use nurt_text::search::SearchOptions;
///
/// let options = SearchOptions::new().case_sensitive(false).whole_word(true).context(2).max_per_file(Some(10));
/// # let _ = options;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchOptions {
    pub(super) case_sensitive: bool,
    pub(super) whole_word: bool,
    pub(super) multiline: bool,
    pub(super) invert: bool,
    pub(super) only_matching: bool,
    pub(super) before: usize,
    pub(super) after: usize,
    pub(super) max_line: Option<usize>,
    pub(super) max_per_file: Option<u64>,
    pub(super) backtrack_limit: usize,
}

impl Default for SearchOptions {
    /// Returns the default options of the `search` command.
    fn default() -> Self {
        Self {
            case_sensitive: true,
            whole_word: false,
            multiline: false,
            invert: false,
            only_matching: false,
            before: 0,
            after: 0,
            max_line: Some(DEFAULT_MAX_LINE),
            max_per_file: None,
            backtrack_limit: DEFAULT_BACKTRACK_LIMIT,
        }
    }
}

impl SearchOptions {
    /// Options with the defaults of the `search` command.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether letter case is significant; `false` folds case by Unicode
    /// rules for every pattern.
    #[must_use]
    pub const fn case_sensitive(mut self, yes: bool) -> Self {
        self.case_sensitive = yes;
        self
    }

    /// Whether a match must not be preceded or followed by a word
    /// character (a Unicode letter, digit, mark or connector punctuation).
    #[must_use]
    pub const fn whole_word(mut self, yes: bool) -> Self {
        self.whole_word = yes;
        self
    }

    /// Whether a match may cross line breaks; a hit is then the block of
    /// lines covered by matches that touch each other.
    #[must_use]
    pub const fn multiline(mut self, yes: bool) -> Self {
        self.multiline = yes;
        self
    }

    /// Whether the hits are the lines without a match.
    #[must_use]
    pub const fn invert(mut self, yes: bool) -> Self {
        self.invert = yes;
        self
    }

    /// Whether `max_per_file` counts matches instead of hits; the caller
    /// shows the matched text instead of the line.
    #[must_use]
    pub const fn only_matching(mut self, yes: bool) -> Self {
        self.only_matching = yes;
        self
    }

    /// Number of lines shown before and after each hit.
    #[must_use]
    pub const fn context(self, lines: usize) -> Self {
        self.before(lines).after(lines)
    }

    /// Number of lines shown before each hit.
    #[must_use]
    pub const fn before(mut self, lines: usize) -> Self {
        self.before = lines;
        self
    }

    /// Number of lines shown after each hit.
    #[must_use]
    pub const fn after(mut self, lines: usize) -> Self {
        self.after = lines;
        self
    }

    /// Number of characters after which [`super::Hit::text`] and
    /// [`super::ContextLine::text`] shorten a line; 0 keeps every line whole.
    #[must_use]
    pub const fn max_line(mut self, characters: usize) -> Self {
        self.max_line = if characters == 0 {
            None
        } else {
            Some(characters)
        };
        self
    }

    /// Largest number of hits, or of matches with `only_matching`, passed
    /// to the sink; `None` or `Some(0)` for no limit, as `max_line(0)` and the
    /// parameter `max_per_file` of the command `search`.
    #[must_use]
    pub const fn max_per_file(mut self, limit: Option<u64>) -> Self {
        self.max_per_file = match limit {
            Some(0) => None,
            other => other,
        };
        self
    }

    /// Step limit of the backtracking engine for one search of a line, or
    /// of the whole text with `multiline`.
    #[must_use]
    pub const fn backtrack_limit(mut self, steps: usize) -> Self {
        self.backtrack_limit = steps;
        self
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
