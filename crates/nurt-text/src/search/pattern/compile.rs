// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-text::search::pattern::compile
// Responsibility:   Compilation of the patterns of a search and the errors that it reports.
// Dependencies:     aho_corasick, fancy_regex, grep_regex, nurt_text::search::pattern
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Compilation of the patterns of a search and the errors that it reports.

use super::*;
use crate::search::error::SearchError;
use aho_corasick::{AhoCorasick, MatchKind};
use fancy_regex::BytesMode;
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use memchr::memmem;
use nurt_contracts::value::RegexFlags;

/// Compiles the literal `text` of the pattern `index`: a fast substring finder, or a linear expression when the match ignores case or must be a whole word.
///
/// # Errors
///
/// Returns a [`SearchError`] when the expression exceeds the size limit.
pub(super) fn compile_literal(
    index: usize,
    text: &str,
    settings: CompileSettings,
) -> Result<CompiledPattern, SearchError> {
    let flags = InlineFlags {
        case_insensitive: settings.case_insensitive,
        dot_all: false,
        extended: false,
    };
    let source = inline_source(&regex::escape(text), flags, settings.whole_word);
    let engine = if settings.case_insensitive || settings.whole_word {
        Engine::Linear(build_linear(&source).map_err(|error| linear_error(index, None, &error))?)
    } else {
        Engine::Literal(memmem::Finder::new(text.as_bytes()).into_owned())
    };
    Ok(CompiledPattern {
        engine,
        line_source: Some(source),
        by_line: false,
        names: vec![None],
    })
}

/// Compiles the regular expression of the pattern `index` with its flags; a construct that only the backtracking engine supports selects that engine.
///
/// # Errors
///
/// Returns a [`SearchError`] when the expression is invalid or too large.
pub(super) fn compile_regex(
    index: usize,
    source: &str,
    flags: RegexFlags,
    settings: CompileSettings,
) -> Result<CompiledPattern, SearchError> {
    let flags = InlineFlags {
        case_insensitive: settings.case_insensitive || flags.case_insensitive,
        dot_all: flags.dot_matches_new_line,
        extended: flags.extended,
    };
    let checked = regex::bytes::RegexBuilder::new(source)
        .case_insensitive(flags.case_insensitive)
        .multi_line(true)
        .crlf(true)
        .dot_matches_new_line(flags.dot_all)
        .ignore_whitespace(flags.extended)
        .build();
    match checked {
        Ok(regex) => {
            let line_source = inline_source(source, flags, settings.whole_word);
            let regex = if settings.whole_word {
                build_linear(&line_source).map_err(|error| linear_error(index, None, &error))?
            } else {
                regex
            };
            let names = regex
                .capture_names()
                .map(|name| name.map(str::to_owned))
                .collect();
            Ok(CompiledPattern {
                engine: Engine::Linear(regex),
                line_source: Some(line_source),
                by_line: source.contains(r"\A") || source.contains(r"\z"),
                names,
            })
        }
        Err(regex::Error::Syntax(text)) => {
            compile_backtracking(index, source, flags, settings, &text)
        }
        Err(error) => Err(linear_error(index, Some(source), &error)),
    }
}

/// Compiles a pattern the linear engine rejected; `linear_message` is the
/// rejection, reported when the backtracking engine rejects the pattern too
/// and the rejection is not about a construct only that engine supports.
fn compile_backtracking(
    index: usize,
    source: &str,
    flags: InlineFlags,
    settings: CompileSettings,
    linear_message: &str,
) -> Result<CompiledPattern, SearchError> {
    let built = fancy_regex::RegexBuilder::new(source)
        .case_insensitive(flags.case_insensitive)
        .multi_line(true)
        .crlf(true)
        .dot_matches_new_line(flags.dot_all)
        .ignore_whitespace(flags.extended)
        .bytes_mode(BytesMode::UnicodeBytes)
        .backtrack_limit(settings.backtrack_limit)
        .build();
    let regex = match built {
        Ok(_) if settings.whole_word => build_backtracking(
            &inline_source(source, flags, true),
            settings.backtrack_limit,
        )
        .map_err(|error| backtracking_error(index, None, &error))?,
        Ok(regex) => regex,
        Err(error) if needs_backtracking(linear_message) => {
            return Err(backtracking_error(index, Some(source), &error));
        }
        Err(_) => return Err(syntax_error(index, source, linear_message)),
    };
    let names = regex
        .capture_names()
        .map(|name| name.map(str::to_owned))
        .collect();
    Ok(CompiledPattern {
        engine: Engine::Backtracking(regex),
        line_source: None,
        by_line: true,
        names,
    })
}

/// Writes `body` with its flags inline, so that the source keeps its meaning
/// when joined with other patterns into the line filter.
///
/// Multi-line mode and CRLF mode are always on: `^` and `$` match at line
/// boundaries and `$` matches before `\r\n`. In extended mode a line break
/// before the closing parenthesis ends a trailing `#` comment of `body`.
fn inline_source(body: &str, flags: InlineFlags, whole_word: bool) -> String {
    let mut source = String::with_capacity(body.len() + WORD_START.len() + WORD_END.len() + 8);
    if whole_word {
        source.push_str(WORD_START);
    }
    source.push_str("(?mR");
    for (set, letter) in [
        (flags.case_insensitive, 'i'),
        (flags.dot_all, 's'),
        (flags.extended, 'x'),
    ] {
        if set {
            source.push(letter);
        }
    }
    source.push(':');
    source.push_str(body);
    if flags.extended {
        source.push('\n');
    }
    source.push(')');
    if whole_word {
        source.push_str(WORD_END);
    }
    source
}

/// Builds a linear-time expression from the source.
///
/// # Errors
///
/// Returns the error of the engine when the source is invalid or too large.
fn build_linear(source: &str) -> Result<regex::bytes::Regex, regex::Error> {
    regex::bytes::RegexBuilder::new(source).build()
}

/// Builds a backtracking expression from the source with the step limit `limit`.
///
/// # Errors
///
/// Returns the error of the engine when the source is invalid.
fn build_backtracking(
    source: &str,
    limit: usize,
) -> Result<fancy_regex::Regex, fancy_regex::Error> {
    fancy_regex::RegexBuilder::new(source)
        .bytes_mode(BytesMode::UnicodeBytes)
        .backtrack_limit(limit)
        .build()
}

/// Returns an automaton that finds all literal patterns at once, or `None` when there are fewer than two patterns or one of them is not a non-empty literal.
pub(super) fn literal_automaton(patterns: &[CompiledPattern]) -> Option<AhoCorasick> {
    if patterns.len() < 2 {
        return None;
    }
    let needles = patterns
        .iter()
        .map(|pattern| pattern.literal_needle().filter(|needle| !needle.is_empty()))
        .collect::<Option<Vec<_>>>()?;
    AhoCorasick::builder()
        .match_kind(MatchKind::LeftmostFirst)
        .build(needles)
        .ok()
}

/// Builds the line filter; a pattern that contains a line break or a
/// backtracking construct leaves the reader search to the in-memory search.
pub(super) fn line_matcher(patterns: &[CompiledPattern]) -> Option<RegexMatcher> {
    if patterns.is_empty() {
        return None;
    }
    let sources = patterns
        .iter()
        .map(|pattern| pattern.line_source.as_deref())
        .collect::<Option<Vec<_>>>()?;
    RegexMatcherBuilder::new()
        .line_terminator(Some(LINE_TERMINATOR))
        .build_many(&sources)
        .ok()
}

/// Whether the linear engine rejected a construct that only the
/// backtracking engine supports: look-around or a back-reference.
fn needs_backtracking(linear_message: &str) -> bool {
    linear_message.contains("look-around") || linear_message.contains("backreferences")
}

/// Converts an error of the linear engine into the search error of the pattern `index`.
fn linear_error(index: usize, source: Option<&str>, error: &regex::Error) -> SearchError {
    match (error, source) {
        (regex::Error::CompiledTooBig(limit), _) => SearchError::TooLarge {
            pattern: index,
            limit: *limit,
        },
        (regex::Error::Syntax(text), Some(source)) => syntax_error(index, source, text),
        (other, _) => SearchError::Pattern {
            pattern: index,
            position: None,
            message: lower_first(&other.to_string()),
        },
    }
}

/// Converts the diagnostic of the linear engine into an error with the
/// position of the first marked character.
///
/// The diagnostic quotes a single-line pattern indented by four spaces and
/// marks the offending characters with `^` on the next line; the message
/// follows `error: ` on the last line.
fn syntax_error(index: usize, source: &str, text: &str) -> SearchError {
    const QUOTE_INDENT: usize = 4;
    let message = text
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("error: "))
        .unwrap_or(text);
    let position = if source.contains('\n') {
        None
    } else {
        text.lines()
            .nth(2)
            .and_then(|marks| marks.find('^'))
            .and_then(|column| column.checked_sub(QUOTE_INDENT))
            .map(|column| column + 1)
    };
    SearchError::Pattern {
        pattern: index,
        position,
        message: lower_first(message),
    }
}

/// Converts an error of the backtracking engine into the search error of the pattern `index`, with the position when the source is known.
fn backtracking_error(
    index: usize,
    source: Option<&str>,
    error: &fancy_regex::Error,
) -> SearchError {
    match error {
        fancy_regex::Error::ParseError(offset, kind) => SearchError::Pattern {
            pattern: index,
            position: source
                .and_then(|source| source.get(..*offset))
                .map(|prefix| prefix.chars().count() + 1),
            message: lower_first(&kind.to_string()),
        },
        fancy_regex::Error::CompileError(kind) => SearchError::Pattern {
            pattern: index,
            position: None,
            message: lower_first(&kind.to_string()),
        },
        other => SearchError::Pattern {
            pattern: index,
            position: None,
            message: lower_first(&other.to_string()),
        },
    }
}

/// Lower-cases the first character, the form of every message of the
/// program.
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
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
///
/// The examples show a line break written in an expression, a class of line breaks, a negated class and an escaped backslash.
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

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
