// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::position
// Responsibility:   Positions of tokens and syntax tree nodes in the source text.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Positions of tokens and syntax tree nodes in the source text.
//!
//! Offsets are byte offsets into the UTF-8 source. Lines and columns are
//! 1-based; a column counts UTF-16 code units from the start of the line,
//! the unit PowerShell reports in `InvocationInfo.OffsetInLine` and in the
//! `Extent` of its syntax tree.

use std::fmt;

/// A point in the source text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Position {
    /// Byte offset from the start of the source.
    pub offset: u32,
    /// Line number, starting at 1.
    pub line: u32,
    /// Column in UTF-16 code units, starting at 1.
    pub column: u32,
}

impl Position {
    /// Position of the first character of a source.
    pub const START: Position = Position {
        offset: 0,
        line: 1,
        column: 1,
    };
}

impl fmt::Display for Position {
    /// Writes the line and the column of the position.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// The extent of a token or a node: from `start` (inclusive) to `end`
/// (exclusive).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    /// First character of the extent.
    pub start: Position,
    /// Position immediately after the last character of the extent.
    pub end: Position,
}

impl Span {
    /// Creates a span from its two ends.
    #[must_use]
    pub const fn new(start: Position, end: Position) -> Self {
        Span { start, end }
    }

    /// An empty span at `at`, used for nodes the parser inserts when it
    /// recovers from an error.
    #[must_use]
    pub const fn empty(at: Position) -> Self {
        Span { start: at, end: at }
    }

    /// The smallest span that covers `self` and `other`.
    #[must_use]
    pub fn cover(self, other: Span) -> Span {
        let start = if other.start.offset < self.start.offset {
            other.start
        } else {
            self.start
        };
        let end = if other.end.offset > self.end.offset {
            other.end
        } else {
            self.end
        };
        Span { start, end }
    }

    /// Length of the extent in bytes.
    #[must_use]
    pub fn len(self) -> usize {
        self.end.offset.saturating_sub(self.start.offset) as usize
    }

    /// Whether the extent covers no character.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.end.offset <= self.start.offset
    }

    /// The text of the extent in `source`, or an empty text when the span
    /// lies outside `source` or splits a character.
    #[must_use]
    pub fn text(self, source: &str) -> &str {
        source
            .get(self.start.offset as usize..self.end.offset as usize)
            .unwrap_or("")
    }
}

impl fmt::Display for Span {
    /// Writes the start and the end of the span.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.start, self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::{Position, Span};

    /// Creates a position at the offset and the column for the tests.
    fn at(offset: u32, column: u32) -> Position {
        Position {
            offset,
            line: 1,
            column,
        }
    }

    /// Covers the case: cover takes the outer ends.
    #[test]
    fn cover_takes_the_outer_ends() {
        let left = Span::new(at(2, 3), at(5, 6));
        let right = Span::new(at(4, 5), at(9, 10));
        assert_eq!(left.cover(right), Span::new(at(2, 3), at(9, 10)));
        assert_eq!(right.cover(left), Span::new(at(2, 3), at(9, 10)));
    }

    /// Covers the case: text returns the extent.
    #[test]
    fn text_returns_the_extent() {
        let span = Span::new(at(4, 5), at(9, 10));
        assert_eq!(span.text("Get-ChildItem"), "Child");
        assert_eq!(span.len(), 5);
        assert!(Span::empty(at(3, 4)).is_empty());
        assert_eq!(Span::new(at(20, 21), at(30, 31)).text("short"), "");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
