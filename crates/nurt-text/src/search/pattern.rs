// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-text::search::pattern
// Responsibility:   Compilation of search patterns into matching engines.
// Dependencies:     aho_corasick, fancy_regex, grep_regex, memchr, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Compilation of search patterns into matching engines.

use aho_corasick::AhoCorasick;
use grep_regex::RegexMatcher;
use memchr::memmem;
use nurt_contracts::record::RegexEngine;
use nurt_contracts::value::RegexFlags;

use super::error::SearchError;

/// Compilation of the patterns and the errors of the search.
mod compile;
use compile::{compile_literal, compile_regex, line_matcher, literal_automaton};

/// Default limit of steps of the backtracking engine for one search.
pub const DEFAULT_BACKTRACK_LIMIT: usize = 1_000_000;

/// Word boundary written before a pattern when `whole_word` is set: the
/// preceding character, if any, is not a word character.
const WORD_START: &str = r"\b{start-half}";

/// Word boundary written after a pattern when `whole_word` is set: the
/// following character, if any, is not a word character.
const WORD_END: &str = r"\b{end-half}";

/// Line terminator of the line-oriented reader search.
const LINE_TERMINATOR: u8 = b'\n';

/// Search pattern.
///
/// A [`Pattern::Literal`] matches its text character for character; a
/// [`Pattern::Regex`] is a regular expression in the dialect of the
/// language (see the [module documentation](super)).
///
/// # Examples
///
/// ```
/// use nurt_contracts::value::RegexFlags;
/// use nurt_text::search::Pattern;
///
/// let literal = Pattern::literal("a.b");
/// let regex = Pattern::regex(r"\d{4}");
/// let flags: RegexFlags = "i".parse().unwrap();
/// let insensitive = Pattern::regex_with_flags("warning", flags);
/// assert_ne!(literal, regex);
/// assert_ne!(regex, insensitive);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Pattern {
    /// Text matched character for character.
    Literal(String),
    /// Regular expression.
    Regex {
        /// Source of the expression, without the enclosing slashes.
        source: String,
        /// Flags written after the closing slash.
        flags: RegexFlags,
    },
}

impl Pattern {
    /// Creates a literal pattern.
    #[must_use]
    pub fn literal(text: impl Into<String>) -> Self {
        Self::Literal(text.into())
    }

    /// Creates a regular expression without flags.
    #[must_use]
    pub fn regex(source: impl Into<String>) -> Self {
        Self::regex_with_flags(source, RegexFlags::default())
    }

    /// Creates a regular expression with flags.
    #[must_use]
    pub fn regex_with_flags(source: impl Into<String>, flags: RegexFlags) -> Self {
        Self::Regex {
            source: source.into(),
            flags,
        }
    }
}

/// Whether the regular expression `source` names a line break outside a
/// negated character class: a line feed or a carriage return written as `\n`
/// or `\r`, or as the character itself. Such an expression can only match
/// when a match may cross lines, so the commands that search text treat it
/// as `multiline` instead of finding nothing.
///
/// # Examples
///
/// ```
/// use nurt_text::search::regex_crosses_lines;
///
/// assert!(regex_crosses_lines(r"fn a\(\)\n\{"));
/// assert!(regex_crosses_lines(r"[\r\n]+"));
/// assert!(!regex_crosses_lines(r"[^\n]*"));
/// assert!(!regex_crosses_lines(r"a\\n"));
/// ```
#[must_use]
pub fn regex_crosses_lines(source: &str) -> bool {
    let mut chars = source.chars().peekable();
    let mut negated_class: Option<bool> = None;
    while let Some(c) = chars.next() {
        let excluded = negated_class == Some(true);
        match c {
            '\\' => {
                if matches!(chars.next(), Some('n' | 'r')) && !excluded {
                    return true;
                }
            }
            '\n' | '\r' if !excluded => return true,
            '[' if negated_class.is_none() => {
                let negated = chars.next_if_eq(&'^').is_some();
                negated_class = Some(negated);
                chars.next_if_eq(&']');
            }
            ']' if negated_class.is_some() => negated_class = None,
            _ => {}
        }
    }
    false
}

/// Settings shared by every pattern of a searcher.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CompileSettings {
    pub(crate) case_insensitive: bool,
    pub(crate) whole_word: bool,
    pub(crate) backtrack_limit: usize,
}

/// Flags written inline into the source of a compiled expression.
#[derive(Debug, Clone, Copy)]
struct InlineFlags {
    case_insensitive: bool,
    dot_all: bool,
    extended: bool,
}

/// The backtracking engine stopped at its step limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StepLimit;

/// Span of a match as byte offsets into the searched slice.
pub(crate) type Span = (usize, usize);

#[derive(Debug)]
enum Engine {
    Literal(memmem::Finder<'static>),
    Linear(regex::bytes::Regex),
    Backtracking(fancy_regex::Regex),
}

/// One pattern compiled for its engine.
#[derive(Debug)]
pub(crate) struct CompiledPattern {
    engine: Engine,
    /// Source for the line filter of the reader search; `None` for patterns
    /// that need the backtracking engine.
    line_source: Option<String>,
    /// Whether the pattern is searched in each line as a separate text
    /// without `multiline`: backtracking patterns, so that look-around stays
    /// within the line, and patterns with `\A` or `\z`, which then anchor to
    /// the line as in the reader search.
    by_line: bool,
    /// Capture group names by group index; index 0 is the whole match.
    names: Vec<Option<String>>,
}

impl CompiledPattern {
    /// Compiles `pattern`, the pattern at `index` in the list of patterns.
    pub(crate) fn new(
        index: usize,
        pattern: &Pattern,
        settings: CompileSettings,
    ) -> Result<Self, SearchError> {
        match pattern {
            Pattern::Literal(text) => compile_literal(index, text, settings),
            Pattern::Regex { source, flags } => compile_regex(index, source, *flags, settings),
        }
    }

    /// Engine reported in the results of this pattern.
    pub(crate) fn engine(&self) -> RegexEngine {
        match self.engine {
            Engine::Literal(_) | Engine::Linear(_) => RegexEngine::Linear,
            Engine::Backtracking(_) => RegexEngine::Backtracking,
        }
    }

    pub(crate) const fn searches_by_line(&self) -> bool {
        self.by_line
    }

    pub(crate) fn names(&self) -> &[Option<String>] {
        &self.names
    }

    fn literal_needle(&self) -> Option<&[u8]> {
        match &self.engine {
            Engine::Literal(finder) => Some(finder.needle()),
            Engine::Linear(_) | Engine::Backtracking(_) => None,
        }
    }

    /// Finds the leftmost match that starts at `from` or later and ends at
    /// `bound` or earlier; text after `bound` is not visible to the engine.
    pub(crate) fn find(
        &self,
        haystack: &[u8],
        from: usize,
        bound: usize,
    ) -> Result<Option<Span>, StepLimit> {
        let Some(visible) = haystack.get(..bound) else {
            return Ok(None);
        };
        if from > bound {
            return Ok(None);
        }
        match &self.engine {
            Engine::Literal(finder) => Ok(visible
                .get(from..)
                .and_then(|rest| finder.find(rest))
                .map(|at| (from + at, from + at + finder.needle().len()))),
            Engine::Linear(regex) => Ok(regex.find_at(visible, from).map(|m| (m.start(), m.end()))),
            Engine::Backtracking(regex) => regex
                .find_from_pos(visible, from)
                .map(|found| found.map(|m| (m.start(), m.end())))
                .map_err(|_| StepLimit),
        }
    }

    /// Spans of the capture groups of the match that starts at `start`, with
    /// the same visibility rule as [`CompiledPattern::find`].
    pub(crate) fn captures(
        &self,
        haystack: &[u8],
        start: usize,
        bound: usize,
    ) -> Option<Vec<Option<Span>>> {
        let visible = haystack.get(..bound)?;
        let groups = match &self.engine {
            Engine::Literal(finder) => {
                let end = start + finder.needle().len();
                (visible.get(start..end)? == finder.needle()).then(|| vec![Some((start, end))])?
            }
            Engine::Linear(regex) => {
                let found = regex.captures_at(visible, start)?;
                (0..found.len())
                    .map(|i| found.get(i).map(|m| (m.start(), m.end())))
                    .collect()
            }
            Engine::Backtracking(regex) => {
                let found = regex.captures_from_pos(visible, start).ok()??;
                (0..found.len())
                    .map(|i| found.get(i).map(|m| (m.start(), m.end())))
                    .collect()
            }
        };
        let whole: &Option<Span> = groups.first()?;
        (whole.map(|(s, _)| s) == Some(start)).then_some(groups)
    }
}

/// Every pattern of a searcher with the engines shared by all of them.
#[derive(Debug)]
pub(crate) struct PatternSet {
    patterns: Vec<CompiledPattern>,
    /// Leftmost-first automaton over all patterns when every pattern is a
    /// non-empty case-sensitive literal.
    literals: Option<AhoCorasick>,
    /// Line filter of the reader search; `None` when some pattern cannot be
    /// expressed for it.
    line_matcher: Option<RegexMatcher>,
    /// Sources searched independently, computed once for every scan.
    sources: Vec<MatchSource>,
}

/// Source of matches within a [`PatternSet`]: one pattern or the automaton
/// over all literals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MatchSource {
    Pattern(usize),
    Literals,
}

impl PatternSet {
    pub(crate) fn new(
        patterns: &[Pattern],
        settings: CompileSettings,
    ) -> Result<Self, SearchError> {
        let patterns = patterns
            .iter()
            .enumerate()
            .map(|(index, pattern)| CompiledPattern::new(index, pattern, settings))
            .collect::<Result<Vec<_>, _>>()?;
        let literals = literal_automaton(&patterns);
        let line_matcher = line_matcher(&patterns);
        let sources = if literals.is_some() {
            vec![MatchSource::Literals]
        } else {
            (0..patterns.len()).map(MatchSource::Pattern).collect()
        };
        Ok(Self {
            patterns,
            literals,
            line_matcher,
            sources,
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.patterns.len()
    }

    pub(crate) fn get(&self, index: usize) -> Option<&CompiledPattern> {
        self.patterns.get(index)
    }

    pub(crate) fn line_matcher(&self) -> Option<&RegexMatcher> {
        self.line_matcher.as_ref()
    }

    /// Sources searched independently and merged by leftmost start.
    pub(crate) fn sources(&self) -> &[MatchSource] {
        &self.sources
    }

    pub(crate) fn searches_by_line(&self, source: MatchSource) -> bool {
        match source {
            MatchSource::Pattern(index) => self
                .get(index)
                .is_some_and(CompiledPattern::searches_by_line),
            MatchSource::Literals => false,
        }
    }

    /// Finds the leftmost match of `source` as `(pattern, start, end)`.
    pub(crate) fn find(
        &self,
        source: MatchSource,
        haystack: &[u8],
        from: usize,
        bound: usize,
    ) -> Result<Option<(usize, usize, usize)>, StepLimit> {
        match source {
            MatchSource::Pattern(index) => {
                let Some(pattern) = self.get(index) else {
                    return Ok(None);
                };
                Ok(pattern
                    .find(haystack, from, bound)?
                    .map(|(s, e)| (index, s, e)))
            }
            MatchSource::Literals => Ok(self.find_literals(haystack, from, bound)),
        }
    }

    fn find_literals(
        &self,
        haystack: &[u8],
        from: usize,
        bound: usize,
    ) -> Option<(usize, usize, usize)> {
        let automaton = self.literals.as_ref()?;
        let visible = haystack.get(..bound)?;
        if from > bound {
            return None;
        }
        let input = aho_corasick::Input::new(visible).span(from..bound);
        automaton
            .find(input)
            .map(|m| (m.pattern().as_usize(), m.start(), m.end()))
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
