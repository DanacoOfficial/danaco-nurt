// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-syntax::parse::interpolate
// Responsibility:   Values inserted into a text literal: `"{@dir}/file"` is the call `format("{}/file", @dir)`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Values inserted into a text literal: `"{@dir}/file"` is the call
//! `format("{}/file", @dir)`.
//!
//! Only `{@` starts a place for a value; a `{` that is not followed by `@`
//! is the character itself, and `{{@` is the characters `{@`. A place is a
//! reference, `{@name}` or `{@name.field}`. The text becomes a call of
//! `format` with a template in which the places are `{}` and the other braces
//! are doubled, so the value is inserted as one piece of text: it is never
//! split into words and never read as a pattern. Raw texts hold no places.

use nurt_contracts::ast::{Expr, Ref};

use super::{Parser, error};
use crate::error::SyntaxError;
use crate::lex::Token;

/// Opening of a place for a value.
const OPEN: &str = "{@";
/// The characters of the opening, written as text.
const ESCAPED_OPEN: &str = "{{@";

/// The expression of a decoded text literal: the text itself, or the call of
/// `format` when the text holds places for values.
///
/// # Errors
///
/// Returns `E_SYNTAX` for a `{@` that is not followed by a reference and `}`.
pub(super) fn interpolate(p: &Parser<'_>, token: &Token, value: Expr) -> Result<Expr, SyntaxError> {
    let Expr::Text { v: text, span } = value else {
        return Ok(value);
    };
    if !text.contains(OPEN) {
        return Ok(Expr::Text { v: text, span });
    }
    let mut template = String::with_capacity(text.len());
    let mut references: Vec<Expr> = Vec::new();
    let mut rest = text.as_str();
    while let Some(at) = rest.find('{') {
        template.push_str(&rest[..at].replace('}', "}}"));
        let after = &rest[at..];
        if let Some(tail) = after.strip_prefix(ESCAPED_OPEN) {
            template.push_str(ESCAPED_OPEN);
            rest = tail;
        } else if let Some(tail) = after.strip_prefix(OPEN) {
            let (reference, remaining) = read_reference(p, token, tail)?;
            template.push_str("{}");
            references.push(Expr::Ref(reference));
            rest = remaining;
        } else {
            template.push_str("{{");
            rest = &after[1..];
        }
    }
    template.push_str(&rest.replace('}', "}}"));
    if references.is_empty() {
        return Ok(Expr::Text {
            v: text.replace(ESCAPED_OPEN, OPEN),
            span,
        });
    }
    let mut args = Vec::with_capacity(references.len() + 1);
    args.push(Expr::Text {
        v: template,
        span: None,
    });
    args.extend(references);
    Ok(Expr::Call {
        function: "format".to_owned(),
        args,
        names: Vec::new(),
        span,
    })
}

/// The reference of a place after its `{@`, and the text after its `}`.
fn read_reference<'t>(
    p: &Parser<'_>,
    token: &Token,
    tail: &'t str,
) -> Result<(Ref, &'t str), SyntaxError> {
    let Some(end) = tail.find('}') else {
        return Err(error::bad_interpolation(p, token, tail));
    };
    let content = &tail[..end];
    if !content.split('.').all(is_name) {
        return Err(error::bad_interpolation(p, token, content));
    }
    let mut names = content.split('.');
    let name = names.next().unwrap_or_default().to_owned();
    let fields = names.map(str::to_owned).collect();
    let reference = Ref {
        name,
        fields,
        span: Some(token.span),
    };
    Ok((reference, &tail[end + 1..]))
}

/// Whether the text is an identifier of a name: a lower case letter followed
/// by lower case letters, digits and `_`.
fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
