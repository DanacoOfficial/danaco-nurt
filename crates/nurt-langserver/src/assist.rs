// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-langserver::assist
// Responsibility:   Completion and hover from the command catalog and the help.
// Dependencies:     lsp_types, nurt_bind, nurt_contracts, nurt_help, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Completion and hover from the command catalog and the help.

use std::ops::Range;

use lsp_types::{
    CompletionItem, CompletionItemKind, CompletionTextEdit, Diagnostic, Documentation, Hover,
    HoverContents, MarkupContent, MarkupKind, NumberOrString, Position, TextEdit,
};
use nurt_contracts::spec::{ParamSpec, StageSpec};
use nurt_help::catalog::Catalog as HelpCatalog;
use nurt_help::help::{HelpQuery, TopicKind, render};
use nurt_syntax::lex::Token;
use nurt_syntax::parse::Variant;

use crate::catalog::{self, Commands};
use crate::context::{self, Place, Target};
use crate::fields::{self, InputField};
use crate::position::{Encoding, Lines};

/// Prefix of the sort text of a field, which places fields after the
/// parameters, whose sort texts are digits.
const FIELD_SORT_PREFIX: char = '~';

/// Prefix of the error codes that the help describes.
const ERROR_CODE_PREFIX: &str = "E_";

/// Document state shared by completion, hover and signatures.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Request<'a> {
    /// Text of the document.
    pub(crate) text: &'a str,
    /// Syntax variant of the document.
    pub(crate) variant: Variant,
    /// Position encoding of the session.
    pub(crate) encoding: Encoding,
    /// Command signatures.
    pub(crate) commands: &'a Commands,
    /// Catalog with the documentation, for the help shown on hover.
    pub(crate) help: Option<&'a HelpCatalog>,
    /// Diagnostics published for the document.
    pub(crate) diagnostics: &'a [Diagnostic],
}

/// Returns the completion items at `position`.
pub(crate) fn completion(request: Request<'_>, position: Position) -> Vec<CompletionItem> {
    let lines = Lines::new(request.text);
    let offset = lines.offset(position, request.encoding);
    let tokens = context::tokens(request.text, request.variant);
    let edit = |replace: Range<usize>, text: String| {
        Some(CompletionTextEdit::Edit(TextEdit::new(
            lines.range(replace, request.encoding),
            text,
        )))
    };
    let input_fields = |replace: &Range<usize>| {
        let upstream = context::upstream(request.text, &tokens, offset, request.variant);
        fields::input_fields(request.commands, &upstream)
            .into_iter()
            .map(|input| field_item(input, edit(replace.clone(), input.field.name.clone())))
            .collect::<Vec<_>>()
    };
    match context::place(request.text, &tokens, offset, request.variant) {
        Place::Command { replace } => request
            .commands
            .iter()
            .map(|spec| command_item(spec, edit(replace.clone(), spec.name.clone())))
            .collect(),
        Place::Parameter {
            command,
            used,
            replace,
        } => {
            let Some(spec) = request.commands.get(&command) else {
                return Vec::new();
            };
            let separator = catalog::label_separator(request.variant);
            let mut items: Vec<CompletionItem> = spec
                .params
                .iter()
                .enumerate()
                .filter(|(_, param)| !used.contains(&param.name))
                .map(|(index, param)| {
                    let text = format!("{}{separator}", param.name);
                    param_item(index, param, edit(replace.clone(), text))
                })
                .collect();
            let names_fields = spec
                .positional()
                .iter()
                .any(|param| fields::takes_field(&param.ty));
            if names_fields {
                items.extend(input_fields(&replace));
            }
            items
        }
        Place::Value {
            command,
            param,
            replace,
        } => {
            let Some(param) = request
                .commands
                .get(&command)
                .and_then(|spec| spec.param(&param))
            else {
                return Vec::new();
            };
            let mut items: Vec<CompletionItem> = catalog::enum_values(param)
                .into_iter()
                .map(|value| CompletionItem {
                    label: value.to_owned(),
                    kind: Some(CompletionItemKind::ENUM_MEMBER),
                    detail: Some(param.ty.to_string()),
                    text_edit: edit(replace.clone(), value.to_owned()),
                    ..CompletionItem::default()
                })
                .collect();
            if fields::takes_field(&param.ty) {
                items.extend(input_fields(&replace));
            }
            items
        }
        Place::Field { replace, .. } => input_fields(&replace),
        Place::Reference { names, replace } => names
            .into_iter()
            .map(|name| CompletionItem {
                label: name.clone(),
                kind: Some(CompletionItemKind::VARIABLE),
                text_edit: edit(replace.clone(), name),
                ..CompletionItem::default()
            })
            .collect(),
        Place::Other => Vec::new(),
    }
}

/// Returns the description of the command, parameter or error at
/// `position`.
pub(crate) fn hover(request: Request<'_>, position: Position) -> Option<Hover> {
    let lines = Lines::new(request.text);
    let offset = lines.offset(position, request.encoding);
    let tokens = context::tokens(request.text, request.variant);
    name_hover(request, &lines, &tokens, offset).or_else(|| error_hover(request, position))
}

/// Builds the hover for the name at the position.
fn name_hover(
    request: Request<'_>,
    lines: &Lines<'_>,
    tokens: &[Token],
    offset: usize,
) -> Option<Hover> {
    let (value, range) = match context::target(request.text, tokens, offset, request.variant)? {
        Target::Command { name, range } => {
            let spec = request.commands.get(&name)?;
            (command_text(spec, request.variant, request.help), range)
        }
        Target::Parameter {
            command,
            param,
            range,
        } => {
            let spec = request.commands.get(&command)?;
            let param = spec.param(&param)?;
            (catalog::param_markdown(spec, param, request.variant), range)
        }
    };
    Some(markdown(value, Some(lines.range(range, request.encoding))))
}

/// Describes a command: its call form and its help when the help catalog
/// knows it, otherwise its signature from the catalog.
fn command_text(spec: &StageSpec, variant: Variant, help: Option<&HelpCatalog>) -> String {
    let query = HelpQuery::topic(spec.name.clone()).with_kind(TopicKind::Command);
    match help.map(|help| render(&query, help)) {
        Some(Ok(answer)) => format!(
            "```nurt\n{}\n```\n\n```text\n{}\n```\n",
            catalog::signature(spec, variant),
            answer.body
        ),
        _ => catalog::command_markdown(spec, variant),
    }
}

/// Describes the error code of the diagnostic at `position`.
fn error_hover(request: Request<'_>, position: Position) -> Option<Hover> {
    let help = request.help?;
    let (code, diagnostic) = request.diagnostics.iter().find_map(|diagnostic| {
        let range = diagnostic.range;
        let NumberOrString::String(code) = diagnostic.code.as_ref()? else {
            return None;
        };
        let inside = range.start <= position && position <= range.end;
        (inside && code.starts_with(ERROR_CODE_PREFIX)).then_some((code, diagnostic))
    })?;
    let query = HelpQuery::topic(code.clone()).with_kind(TopicKind::Error);
    let answer = render(&query, help).ok()?;
    Some(markdown(
        format!("```text\n{}\n```\n", answer.body),
        Some(diagnostic.range),
    ))
}

/// Builds the hover with the Markdown text and the range.
fn markdown(value: String, range: Option<lsp_types::Range>) -> Hover {
    Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        }),
        range,
    }
}

/// Builds the completion item of a command.
fn command_item(spec: &StageSpec, text_edit: Option<CompletionTextEdit>) -> CompletionItem {
    CompletionItem {
        label: spec.name.clone(),
        kind: Some(CompletionItemKind::FUNCTION),
        detail: Some(spec.group.clone()),
        documentation: Some(Documentation::String(spec.summary.clone())),
        text_edit,
        ..CompletionItem::default()
    }
}

/// Completion item of the parameter at `index` of its signature; the sort
/// text keeps the signature order.
fn param_item(
    index: usize,
    param: &ParamSpec,
    text_edit: Option<CompletionTextEdit>,
) -> CompletionItem {
    CompletionItem {
        label: param.name.clone(),
        kind: Some(CompletionItemKind::PROPERTY),
        detail: Some(catalog::param_detail(param)),
        documentation: Some(Documentation::String(param.summary.clone())),
        sort_text: Some(format!("{index:04}")),
        filter_text: Some(param.name.clone()),
        text_edit,
        ..CompletionItem::default()
    }
}

/// Builds the completion item of a field.
fn field_item(input: InputField<'_>, text_edit: Option<CompletionTextEdit>) -> CompletionItem {
    CompletionItem {
        label: input.field.name.clone(),
        kind: Some(CompletionItemKind::FIELD),
        detail: Some(format!("field of {}", input.kind)),
        documentation: Some(Documentation::String(input.field.summary.clone())),
        sort_text: Some(format!("{FIELD_SORT_PREFIX}{}", input.field.name)),
        text_edit,
        ..CompletionItem::default()
    }
}

#[cfg(test)]
#[path = "tests/assist.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
