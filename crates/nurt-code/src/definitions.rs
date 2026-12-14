// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-code::definitions
// Responsibility:   Definitions found by name, their body, and the closest names.
// Dependencies:     nurt_contracts, tree_sitter
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Definitions found by name, shared by `code.read` and `code.edit`.
//!
//! A symbol is named by its simple name (`push`) or by a qualified name whose
//! components are separated by `.` or `::` (`Stack.push`, `shapes::area`). A
//! qualified name matches a definition whose container is the container
//! named or ends with it. `closest_names` proposes the names a mistyped
//! symbol may have meant: names that differ in at most two characters when
//! letter case is ignored, nearest first, in a fixed order.
//!
//! `body_parts` finds the body of a definition in the syntax tree, which the
//! editing actions need to keep a signature, to append a member and to keep
//! the indentation of the surroundings.

use std::collections::BTreeSet;

use nurt_contracts::services::SymbolInfo;
use tree_sitter::Node;

use crate::registry::ParsedSource;

/// Largest edit distance of a proposed name.
pub(crate) const MAX_DISTANCE: usize = 2;

/// Most names proposed for a symbol that was not found.
pub(crate) const MAX_SUGGESTIONS: usize = 5;

/// Node kinds that hold the members or the statements of a definition when
/// the grammar gives no field named `body`.
const BODY_KINDS: &[&str] = &[
    "block",
    "statement_block",
    "compound_statement",
    "declaration_list",
    "field_declaration_list",
    "class_body",
    "enum_body",
    "enum_variant_list",
    "enum_class_body",
    "interface_body",
    "object_type",
    "suite",
    "body_statement",
    "function_body",
    "block_statement",
    "namespace_body",
];

/// Deepest level below the definition node searched for the body.
const BODY_SEARCH_DEPTH: usize = 3;

/// Name of a symbol as given by the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Wanted {
    /// Container named by the caller, in the form with `.` separators.
    pub(crate) container: Option<String>,
    /// Simple name.
    pub(crate) simple: String,
}

impl Wanted {
    /// Splits `name` at its last separator; `::` and `.` separate alike.
    ///
    /// ```text
    /// Stack.push  ->  container Stack, name push
    /// shapes::area -> container shapes, name area
    /// push        ->  no container, name push
    /// ```
    /// The example shows the use of `parse`.
    pub(crate) fn parse(name: &str) -> Self {
        let name = name.trim().replace("::", ".");
        match name.rsplit_once('.') {
            Some((container, simple)) if !container.is_empty() && !simple.is_empty() => Self {
                container: Some(container.to_owned()),
                simple: simple.to_owned(),
            },
            _ => Self {
                container: None,
                simple: name,
            },
        }
    }

    /// Whether `info` is a definition of the named symbol.
    pub(crate) fn matches(&self, info: &SymbolInfo) -> bool {
        info.name == self.simple
            && self
                .container
                .as_deref()
                .is_none_or(|wanted| in_container(info, wanted))
    }
}

/// Whether the container of `info` is `wanted` or ends with it.
fn in_container(info: &SymbolInfo, wanted: &str) -> bool {
    info.container.as_deref().is_some_and(|actual| {
        let actual = actual.replace("::", ".");
        actual == wanted
            || actual
                .strip_suffix(wanted)
                .is_some_and(|outer| outer.ends_with('.'))
    })
}

/// Name of a definition with its container, `Container.name`.
pub(crate) fn qualified_name(info: &SymbolInfo) -> String {
    match &info.container {
        Some(container) => format!("{container}.{}", info.name),
        None => info.name.clone(),
    }
}

/// Edit distance of two texts: the least number of insertions, deletions and
/// substitutions of characters that turns one into the other.
///
/// ```
/// use nurt_code::definitions::edit_distance;
///
/// assert_eq!(edit_distance("kitten", "sitting"), 3);
/// assert_eq!(edit_distance("push", "push"), 0);
/// ```
/// The example shows the use of `edit_distance`.
#[must_use]
pub fn edit_distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (index, a) in left.chars().enumerate() {
        let mut diagonal = index;
        let mut left_cell = index + 1;
        for (b, cell) in right.iter().zip(row.iter_mut().skip(1)) {
            let above = *cell;
            let cost = usize::from(a != *b);
            left_cell = (diagonal + cost).min(above + 1).min(left_cell + 1);
            *cell = left_cell;
            diagonal = above;
        }
        if let Some(first) = row.first_mut() {
            *first = index + 1;
        }
    }
    row.last().copied().unwrap_or_default()
}

/// Names closest to `wanted` among `known`, for the error of a symbol that
/// was not found.
///
/// Letter case is ignored and only names within [`MAX_DISTANCE`] edits are
/// proposed. The order is fixed: nearest first, then alphabetical, and a name
/// is proposed once. A qualified `wanted` is compared with qualified names.
pub(crate) fn closest_names<'a>(
    wanted: &Wanted,
    known: impl IntoIterator<Item = &'a SymbolInfo>,
) -> Vec<String> {
    let target = match &wanted.container {
        Some(container) => format!("{container}.{}", wanted.simple),
        None => wanted.simple.clone(),
    }
    .to_lowercase();
    let mut found: BTreeSet<(usize, String)> = BTreeSet::new();
    for info in known {
        let name = if wanted.container.is_some() {
            qualified_name(info).replace("::", ".")
        } else {
            info.name.clone()
        };
        let distance = edit_distance(&target, &name.to_lowercase());
        if distance <= MAX_DISTANCE {
            found.insert((distance, name));
        }
    }
    let mut seen = BTreeSet::new();
    found
        .into_iter()
        .filter(|(_, name)| seen.insert(name.clone()))
        .map(|(_, name)| name)
        .take(MAX_SUGGESTIONS)
        .collect()
}

/// Body of a definition in the syntax tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BodyParts {
    /// First byte of the body node.
    pub(crate) start: usize,
    /// Byte after the body node.
    pub(crate) end: usize,
    /// The body is delimited by braces.
    pub(crate) braced: bool,
}

/// Node of the definition whose span is `start..end`: the outermost node of
/// exactly that extent.
fn definition_node<'t>(parsed: &'t ParsedSource<'_>, start: usize, end: usize) -> Option<Node<'t>> {
    let mut node = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(start, end)?;
    while let Some(parent) = node.parent() {
        if parent.start_byte() == start && parent.end_byte() == end {
            node = parent;
        } else {
            break;
        }
    }
    (node.start_byte() == start && node.end_byte() == end).then_some(node)
}

/// Body of the definition `info`, or `None` when it has none (a constant, a
/// declaration without a body).
pub(crate) fn body_parts(parsed: &ParsedSource<'_>, info: &SymbolInfo) -> Option<BodyParts> {
    let start = usize::try_from(info.span.bytes.start).ok()?;
    let end = usize::try_from(info.span.bytes.end).ok()?;
    let node = definition_node(parsed, start, end)?;
    let mut queue = std::collections::VecDeque::from([(node, 0_usize)]);
    while let Some((current, depth)) = queue.pop_front() {
        if let Some(body) = current.child_by_field_name("body") {
            return Some(parts_of(parsed, body));
        }
        let mut cursor = current.walk();
        for child in current.children(&mut cursor) {
            if BODY_KINDS.contains(&child.kind()) {
                return Some(parts_of(parsed, child));
            }
            if depth < BODY_SEARCH_DEPTH && child.is_named() {
                queue.push_back((child, depth + 1));
            }
        }
    }
    None
}

/// Body of the block that directly holds the definition `info`, or `None` for
/// a definition outside any block.
pub(crate) fn container_body_parts(
    parsed: &ParsedSource<'_>,
    info: &SymbolInfo,
) -> Option<BodyParts> {
    let start = usize::try_from(info.span.bytes.start).ok()?;
    let end = usize::try_from(info.span.bytes.end).ok()?;
    let mut node = definition_node(parsed, start, end)?;
    while let Some(parent) = node.parent() {
        if BODY_KINDS.contains(&parent.kind()) {
            return Some(parts_of(parsed, parent));
        }
        node = parent;
    }
    None
}

/// Returns the parts of the body of the node.
fn parts_of(parsed: &ParsedSource<'_>, body: Node<'_>) -> BodyParts {
    BodyParts {
        start: body.start_byte(),
        end: body.end_byte(),
        braced: parsed.source.get(body.start_byte()) == Some(&b'{')
            && parsed.source.get(body.end_byte().saturating_sub(1)) == Some(&b'}'),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: qualified names split at the last separator.
    #[test]
    fn qualified_names_split_at_the_last_separator() {
        let wanted = Wanted::parse("shapes::Circle::area");
        assert_eq!(wanted.container.as_deref(), Some("shapes.Circle"));
        assert_eq!(wanted.simple, "area");
        assert_eq!(Wanted::parse("push").container, None);
        assert_eq!(Wanted::parse(".push").simple, ".push");
    }

    /// Covers the case: the edit distance counts insertions deletions and substitutions.
    #[test]
    fn the_edit_distance_counts_insertions_deletions_and_substitutions() {
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("abc", ""), 3);
        assert_eq!(edit_distance("flaw", "lawn"), 2);
        assert_eq!(edit_distance("za\u{17c}\u{f3}\u{142}\u{107}", "zazolc"), 4);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
