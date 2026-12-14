// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-migrate::segment::bash
// Responsibility:   Statements of a bash script read with `tree-sitter-bash`.
// Dependencies:     tree_sitter
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Statements of a bash script read with `tree-sitter-bash`.

use tree_sitter::Node;

use super::{Analysis, Builder, Join, Part, Statement, contains_kind, line_comment};

/// Commands that change the current directory.
const DIRECTORY_COMMANDS: &[&str] = &["cd", "pushd"];

/// Divides the syntax tree of a Bash script into segments.
pub(super) fn segment(builder: &mut Builder<'_>, root: Node<'_>) {
    let mut cursor = root.walk();
    for child in root.children(&mut cursor) {
        match child.kind() {
            "comment" => {
                let lines = line_comment(super::node_text(builder.source(), child));
                builder.comment(child, lines);
            }
            ";" => builder.separator(),
            "&" => builder.background(child),
            _ if child.is_named() => {
                let analysis = analyze(builder, child);
                builder.statement(child, analysis);
            }
            _ => {}
        }
    }
}

/// Analyzes the node and returns the analysis of the statement it holds.
fn analyze(builder: &Builder<'_>, node: Node<'_>) -> Analysis {
    if node.is_error() {
        return builder.invalid(node);
    }
    if let Some(invalid) = builder.syntax_error(node, &|_| false) {
        return invalid;
    }
    let mut statement = Statement {
        parts: Vec::new(),
        joins: Vec::new(),
    };
    flatten(builder, node, &mut statement);
    Analysis::Statement(statement)
}

/// Flattens the node into the parts of the statement.
fn flatten(builder: &Builder<'_>, node: Node<'_>, statement: &mut Statement) {
    // The grammar attaches a redirection written after a list to the whole
    // list; the shell applies it to the last command of the list.
    if node.kind() == "redirected_statement"
        && let Some(body) = node.child_by_field_name("body")
        && body.kind() == "list"
    {
        flatten(builder, body, statement);
        if let Some(last) = statement.parts.last_mut() {
            last.range.end = node.end_byte();
            last.here_document |= contains_kind(node, "heredoc_redirect");
        }
        return;
    }
    if node.kind() != "list" {
        statement.parts.push(part(builder, node));
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "&&" => statement.joins.push(Join::And),
            "||" => statement.joins.push(Join::Or),
            "comment" => {}
            _ if child.is_named() => flatten(builder, child, statement),
            _ => {}
        }
    }
}

/// Builds the part of the statement from the node, with its variable and directory.
fn part(builder: &Builder<'_>, node: Node<'_>) -> Part {
    let source = builder.source();
    let mut part = builder.part(node);
    part.here_document = contains_kind(node, "heredoc_redirect");
    match node.kind() {
        "variable_assignment" => part.variable = assigned_variable(source, node),
        "command" => part.directory = directory(source, node),
        _ => {}
    }
    part
}

/// Returns the name of the variable that the node assigns.
fn assigned_variable(source: &str, node: Node<'_>) -> Option<String> {
    let mut cursor = node.walk();
    let name = node
        .children(&mut cursor)
        .find(|child| child.kind() == "variable_name")?;
    Some(super::node_text(source, name).to_owned())
}

/// Returns the name of the command of the node.
fn command_name<'s>(source: &'s str, node: Node<'_>) -> Option<&'s str> {
    let name = node.child_by_field_name("name")?;
    Some(super::node_text(source, name))
}

/// Literal target of `cd D` or `pushd D`; `None` for other commands and for
/// targets built from expansions.
fn directory(source: &str, node: Node<'_>) -> Option<String> {
    let name = command_name(source, node)?;
    if !DIRECTORY_COMMANDS.contains(&name) {
        return None;
    }
    let mut cursor = node.walk();
    let mut targets = node
        .children_by_field_name("argument", &mut cursor)
        .filter(|argument| !super::node_text(source, *argument).starts_with('-'));
    let target = targets.next()?;
    if targets.next().is_some() {
        return None;
    }
    literal(source, target)
}

/// Returns the text of the node when it is a literal without expansions.
fn literal(source: &str, node: Node<'_>) -> Option<String> {
    let text = super::node_text(source, node);
    match node.kind() {
        "word" if !text.contains(['$', '*', '?', '[', '\\', '~']) => Some(text.to_owned()),
        "raw_string" => text
            .strip_prefix('\'')
            .and_then(|inner| inner.strip_suffix('\''))
            .map(str::to_owned),
        "string" if node.named_child_count() <= 1 && !text.contains(['$', '`', '\\']) => text
            .strip_prefix('"')
            .and_then(|inner| inner.strip_suffix('"'))
            .map(str::to_owned),
        _ => None,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
