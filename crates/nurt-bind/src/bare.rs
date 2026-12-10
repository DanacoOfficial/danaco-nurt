// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bind::bare
// Responsibility:   Acceptance of unquoted paths in the places of type `path`.
// Dependencies:     nurt_contracts, nurt_correct, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Acceptance of unquoted paths in the places of type `path`.
//!
//! The lexer reads `/tmp` as an unclosed regular expression and
//! `/tmp/a*.txt` as a regular expression with invalid flags; it cannot tell
//! a path from a pattern, because a program that wrote a pattern with a
//! mistake must keep its diagnostic. The place of the argument can: in a
//! place of type `path` no regular expression is valid. This module is the
//! reverse of rule `L22`, which reads a regular expression written in a place
//! of type `path` as a path.
//!
//! [`quote_path_places`] reads the program text with the tolerant lexer,
//! finds the unquoted paths that stand in a place of type `path` and writes
//! them as texts. Tokens in places that take a regular expression, an
//! expression or any value are not touched, and neither are tokens inside
//! brackets, so their errors stay as the lexer reports them.

use std::ops::Range;

use nurt_contracts::kinds::SyntaxVariant;
use nurt_contracts::report::TextPosition;
use nurt_contracts::spec::{ParamType, ScalarType, StageSpec};
use nurt_correct::lexical::paths::quote_bare_path;
use nurt_syntax::lex::{ForeignKind, Glued, LexOptions, Token, TokenKind, tokenize};

use crate::catalog::Catalog;
use crate::correct::quoted;

/// Tokens of `let name =` before the command of the pipeline.
const LET_HEAD_TOKENS: usize = 3;

/// Writes the unquoted paths of `text` that stand in a place of type `path`
/// as texts.
///
/// A path that rule `L21` quotes on its own (`/srv/app/src`) is left to that
/// rule unless `with_quotable` is set; the reading that reports an error for
/// another part of the program sets it, so that the path is not the error.
/// Returns `None` for variant `B`, when no token qualifies and when the text
/// cannot be read.
pub(crate) fn quote_path_places(
    text: &str,
    variant: SyntaxVariant,
    catalog: &Catalog,
    with_quotable: bool,
) -> Option<String> {
    if variant == SyntaxVariant::B {
        return None;
    }
    let options = LexOptions {
        arguments_by_whitespace: true,
        tolerant: true,
        keep_comments: false,
    };
    let tokens = tokenize(text, options).ok()?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut covered = 0;
    for (index, token) in tokens.iter().enumerate() {
        if token.kind != TokenKind::Foreign(ForeignKind::BarePath) || token.range.start < covered {
            continue;
        }
        let range = token.range.start..path_end(text, token.range.end);
        let written = text.get(range.clone())?;
        let at = TextPosition {
            line: token.span.line,
            column: token.span.column,
            length: None,
        };
        if !with_quotable && quote_bare_path(written, at).is_some() {
            continue;
        }
        if in_path_place(&tokens, index, text, catalog) {
            covered = range.end;
            edits.push((range, quoted(written)));
        }
    }
    if edits.is_empty() {
        return None;
    }
    let mut out = text.to_owned();
    for (range, replacement) in edits.into_iter().rev() {
        out.replace_range(range, &replacement);
    }
    Some(out)
}

/// End of the path whose token ends at `end`. The lexer stops a path at
/// `[`, `(` and `{`; in a place of type `path` the path continues through a
/// bracket group closed before whitespace (`/home/user/f[1].txt`) and ends at
/// whitespace, `|`, a quote, a comma, a semicolon or an unmatched bracket.
fn path_end(text: &str, end: usize) -> usize {
    let mut open: Vec<char> = Vec::new();
    let mut balanced = end;
    for (offset, character) in text.get(end..).unwrap_or_default().char_indices() {
        match character {
            '[' | '(' | '{' => open.push(character),
            ']' | ')' | '}' => {
                let expected = match character {
                    ']' => '[',
                    ')' => '(',
                    _ => '{',
                };
                if open.pop() != Some(expected) {
                    return balanced;
                }
            }
            '|' | '"' | '\'' | '`' | ',' | ';' => return balanced,
            other if other.is_whitespace() => return balanced,
            _ => {}
        }
        if open.is_empty() {
            balanced = end + offset + character.len_utf8();
        }
    }
    balanced
}

/// Whether the token at `index` is the value of an argument whose place takes
/// a path and no regular expression.
fn in_path_place(tokens: &[Token], index: usize, text: &str, catalog: &Catalog) -> bool {
    let Some(stage) = Stage::before(tokens, index, text) else {
        return false;
    };
    let Some(spec) = catalog.command(&stage.command) else {
        return false;
    };
    match stage.place {
        Place::Named(name) => spec
            .param(&name)
            .is_some_and(|param| is_path_place(&param.ty)),
        Place::Positional(position) => positional_places(spec, position)
            .is_some_and(|types| types.iter().all(|ty| is_path_place(ty))),
    }
}

/// Types written at the position of the positional argument in the primary
/// signature and in every form of the command; `None` when none defines it.
fn positional_places(spec: &StageSpec, position: usize) -> Option<Vec<&ParamType>> {
    let signature: Vec<&str> = spec
        .positional()
        .into_iter()
        .map(|param| param.name.as_str())
        .collect();
    let forms = spec.forms.iter().map(|form| {
        form.positional
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
    });
    let types: Vec<&ParamType> = std::iter::once(signature)
        .chain(forms)
        .filter_map(|names| {
            names
                .get(position)
                .and_then(|name| spec.param(name))
                .map(|param| &param.ty)
        })
        .collect();
    (!types.is_empty()).then_some(types)
}

/// Whether a place takes a path and cannot take a regular expression, an
/// expression or any value.
fn is_path_place(ty: &ParamType) -> bool {
    let scalars = flatten(ty);
    let path = scalars
        .iter()
        .any(|scalar| matches!(scalar, Some(ScalarType::Path)));
    let open = scalars.iter().any(|scalar| {
        matches!(
            scalar,
            Some(ScalarType::Regex | ScalarType::Any | ScalarType::Expression)
        )
    });
    path && !open
}

/// Scalar types of the alternatives of a place, lists unwrapped; `None` for an
/// alternative that is not a scalar.
fn flatten(ty: &ParamType) -> Vec<Option<ScalarType>> {
    match ty {
        ParamType::Scalar(scalar) => vec![Some(*scalar)],
        ParamType::List(inner) => flatten(inner),
        ParamType::Union(alternatives) => alternatives.iter().flat_map(flatten).collect(),
        _ => vec![None],
    }
}

/// Place of an argument in its stage.
enum Place {
    /// Value of the named argument `name:`.
    Named(String),
    /// Positional argument, counted from 0.
    Positional(usize),
}

/// Command of the stage that contains a token and the place of the token.
struct Stage {
    command: String,
    place: Place,
}

impl Stage {
    /// Reads the stage that contains the token at `index`. Returns `None`
    /// when the token is inside brackets other than the parentheses of a
    /// sub-pipeline, or when a token before it makes its position uncertain.
    fn before(tokens: &[Token], index: usize, text: &str) -> Option<Self> {
        let before = tokens.get(..index)?;
        let mut depth = 0usize;
        let mut start = 0;
        for (position, token) in before.iter().enumerate().rev() {
            match token.kind {
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => depth += 1,
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                    if depth == 0 {
                        if token.kind != TokenKind::LParen {
                            return None;
                        }
                        start = position + 1;
                        break;
                    }
                    depth -= 1;
                }
                TokenKind::PipeGt | TokenKind::Nl if depth == 0 => {
                    start = position + 1;
                    break;
                }
                _ => {}
            }
        }
        if before
            .get(start)
            .is_some_and(|token| token.kind == TokenKind::Let)
        {
            start += LET_HEAD_TOKENS;
        }
        let (command, name_tokens) = command_name(tokens, start, text)?;
        let place = place_of(tokens, start + name_tokens, index, text)?;
        Some(Self { command, place })
    }
}

/// Dotted command name that starts at `start` and the number of its tokens.
fn command_name(tokens: &[Token], start: usize, text: &str) -> Option<(String, usize)> {
    let mut name = String::new();
    let mut cursor = start;
    loop {
        let token = tokens.get(cursor)?;
        if token.kind != TokenKind::Ident {
            return None;
        }
        name.push_str(text.get(token.range.clone())?);
        let joined = tokens
            .get(cursor + 1)
            .is_some_and(|dot| dot.kind == TokenKind::Dot && !dot.space_before && !dot.space_after);
        if !joined {
            return Some((name, cursor - start + 1));
        }
        name.push('.');
        cursor += 2;
    }
}

/// Place of the token at `index`, given the arguments that start at `from`.
fn place_of(tokens: &[Token], from: usize, index: usize, text: &str) -> Option<Place> {
    let previous = index.checked_sub(1).and_then(|before| tokens.get(before));
    if previous.is_some_and(|token| matches!(token.kind, TokenKind::Colon | TokenKind::Eq)) {
        let name = tokens.get(index.checked_sub(2)?)?;
        if name.kind != TokenKind::Ident {
            return None;
        }
        return Some(Place::Named(text.get(name.range.clone())?.to_owned()));
    }
    let mut depth = 0usize;
    let mut count = 0usize;
    for position in from..index {
        let token = tokens.get(position)?;
        let after_name = position
            .checked_sub(1)
            .and_then(|before| tokens.get(before))
            .is_some_and(|token| matches!(token.kind, TokenKind::Colon | TokenKind::Eq));
        match token.kind {
            TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                if depth == 0 && !after_name {
                    count += 1;
                }
                depth += 1;
            }
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                depth = depth.checked_sub(1)?;
            }
            _ if depth > 0 => {}
            TokenKind::Colon | TokenKind::Eq => {}
            _ if is_operand(&token.kind) => {
                if !after_name && !is_argument_name(token) {
                    count += 1;
                }
            }
            _ => return None,
        }
    }
    (depth == 0).then_some(Place::Positional(count))
}

/// Whether the token is the name of a named argument: `name:` or `name=`.
fn is_argument_name(token: &Token) -> bool {
    token.kind == TokenKind::Ident && matches!(token.glued, Glued::Colon | Glued::Equals)
}

/// Whether the token is a complete operand of an argument list.
fn is_operand(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Ident
            | TokenKind::True
            | TokenKind::False
            | TokenKind::Null
            | TokenKind::Text
            | TokenKind::RawText
            | TokenKind::BytesText
            | TokenKind::Regex
            | TokenKind::Int
            | TokenKind::Number
            | TokenKind::Size
            | TokenKind::Duration
            | TokenKind::Foreign(_)
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// Loads the catalog used by the tests.
    fn catalog() -> Catalog {
        Catalog::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog"))
            .expect("reference catalog")
    }

    /// Quotes the places of the text for the tests.
    fn quoted_places(text: &str) -> Option<String> {
        quote_path_places(text, SyntaxVariant::A, &catalog(), false)
    }

    /// Covers the case: quotes a single segment and a pattern in a path place.
    #[test]
    fn quotes_a_single_segment_and_a_pattern_in_a_path_place() {
        assert_eq!(quoted_places("info /tmp").as_deref(), Some("info \"/tmp\""));
        assert_eq!(
            quoted_places("info /tmp/a*.txt").as_deref(),
            Some("info \"/tmp/a*.txt\"")
        );
        assert_eq!(
            quoted_places("info /home/user/f[1].txt").as_deref(),
            Some("info \"/home/user/f[1].txt\"")
        );
    }

    /// Covers the case: leaves a quotable path to the rule unless asked.
    #[test]
    fn leaves_a_quotable_path_to_the_rule_unless_asked() {
        assert!(quoted_places("info /srv/app/a.md").is_none());
        assert_eq!(
            quote_path_places("info /srv/app/a.md", SyntaxVariant::A, &catalog(), true).as_deref(),
            Some("info \"/srv/app/a.md\"")
        );
    }

    /// Covers the case: leaves a regular expression place alone.
    #[test]
    fn leaves_a_regular_expression_place_alone() {
        assert!(quoted_places("search /tmp \"/etc/hostname\"").is_none());
        assert!(quoted_places("search /a.*b/z \"/etc/hostname\"").is_none());
    }

    /// Covers the case: needs variant a or c.
    #[test]
    fn needs_variant_a_or_c() {
        assert!(quote_path_places("info(/tmp)", SyntaxVariant::B, &catalog(), true).is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
