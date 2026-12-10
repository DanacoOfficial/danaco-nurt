// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::xml
// Responsibility:   System.Xml: XmlDocument and its nodes, the [xml] cast and the PowerShell XML adapter.
// Dependencies:     nurt-ps-runtime, nurt-ps-bcl::xpath
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.Xml`.
//!
//! A document is an arena of records ([`Tree`]); every node object a script
//! holds is a handle to one record of a shared tree, so changes made through
//! one handle are visible through all of them, as with .NET nodes. The
//! parser is written for this crate: it reads declarations, processing
//! instructions, comments, CDATA sections, entity and character references,
//! and skips a document type declaration without expanding it.
//!
//! The PowerShell adapter lets `$xml.root.child` read a child element (or its
//! text when the child holds only text) and an attribute by name, and
//! `$xml.root.child = 'text'` set the text of a child element.

use std::sync::Arc;

use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{Value, arg, fold_case};
use parking_lot::Mutex;

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make, state_of};
use crate::files::{read_file_bytes, write_file};
use crate::util::{arg_null, fs_path, no_ctor, not_supported, text_arg, to_bool, to_usize};
use crate::xpath;

/// The kind of a node record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The document node.
    Document,
    /// An element.
    Element,
    /// An attribute.
    Attribute,
    /// Character data.
    Text,
    /// A CDATA section.
    CData,
    /// A comment.
    Comment,
    /// The XML declaration.
    Declaration,
    /// A processing instruction.
    Instruction,
}

/// One node of a tree.
#[derive(Clone, Debug)]
pub(crate) struct Rec {
    /// Kind of the node.
    pub(crate) kind: Kind,
    /// Qualified name of an element, attribute or instruction.
    pub(crate) name: String,
    /// Content of a text-like node or an attribute; the pseudo attributes of
    /// the declaration.
    pub(crate) value: String,
    /// Parent node; the owner element for an attribute.
    pub(crate) parent: Option<usize>,
    /// Child nodes.
    pub(crate) children: Vec<usize>,
    /// Attribute nodes of an element.
    pub(crate) attrs: Vec<usize>,
    /// Whether an element without children is written as `<a />`.
    pub(crate) empty: bool,
}

/// The arena of one document.
#[derive(Debug)]
pub(crate) struct Tree {
    recs: Vec<Rec>,
    preserve: bool,
}

/// Shared handle to a tree.
pub(crate) type Shared = Arc<Mutex<Tree>>;

/// The record answered for an id that is not in the arena.
static MISSING: Rec = Rec {
    kind: Kind::Document,
    name: String::new(),
    value: String::new(),
    parent: None,
    children: Vec::new(),
    attrs: Vec::new(),
    empty: false,
};

/// The innermost open node of a stack that always holds the document.
fn innermost(stack: &[usize]) -> usize {
    stack.last().copied().unwrap_or(0)
}

/// Returns the line ending of the platform.
fn new_line() -> &'static str {
    if cfg!(windows) { "\r\n" } else { "\n" }
}

/// Escapes the text for use as XML content.
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    out
}

/// Escapes the text for use as an XML attribute value.
fn escape_attribute(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            '\t' => out.push_str("&#x9;"),
            other => out.push(other),
        }
    }
    out
}

/// Decodes the entities of the text.
fn decode_entities(text: &str) -> Result<String, String> {
    if !text.contains('&') {
        return Ok(text.to_owned());
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let Some(end) = after.find(';') else {
            return Err("An error occurred while parsing EntityName.".to_owned());
        };
        let name = &after[..end];
        match name {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ if name.starts_with("#x") || name.starts_with("#X") => {
                let code = u32::from_str_radix(&name[2..], 16)
                    .ok()
                    .and_then(char::from_u32);
                match code {
                    Some(c) => out.push(c),
                    None => return Err("Invalid character reference.".to_owned()),
                }
            }
            _ if name.starts_with('#') => {
                let code = name[1..].parse::<u32>().ok().and_then(char::from_u32);
                match code {
                    Some(c) => out.push(c),
                    None => return Err("Invalid character reference.".to_owned()),
                }
            }
            _ => return Err(format!("Reference to undeclared entity '{name}'.")),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// A parse failure with the position .NET reports.
#[derive(Debug)]
pub(crate) struct XmlFailure {
    /// The message, ending with the line and position.
    pub(crate) message: String,
}

struct Cursor<'a> {
    text: &'a str,
    at: usize,
}

impl Cursor<'_> {
    /// Builds the failure with the message and the position.
    fn fail<T>(&self, message: &str) -> Result<T, XmlFailure> {
        let before = &self.text[..self.at.min(self.text.len())];
        let line = before.matches('\n').count() + 1;
        let column = before
            .rsplit('\n')
            .next()
            .map_or(0, |last| last.chars().count())
            + 1;
        Err(XmlFailure {
            message: format!("{message} Line {line}, position {column}."),
        })
    }

    /// Returns the rest of the text.
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    /// Returns whether the rest of the text starts with the prefix.
    fn starts(&self, prefix: &str) -> bool {
        self.rest().starts_with(prefix)
    }

    /// Skips the white space.
    fn skip_space(&mut self) {
        let trimmed = self.rest().trim_start();
        self.at = self.text.len() - trimmed.len();
    }

    /// Reads the name at the current position.
    fn read_name(&mut self) -> Option<String> {
        let rest = self.rest();
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '>' | '=' | '<' | '?'))
            .unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        let name = rest[..end].to_owned();
        self.at += end;
        Some(name)
    }
}

impl Tree {
    /// A tree holding only the document node.
    pub(crate) fn new() -> Tree {
        Tree {
            recs: vec![Rec {
                kind: Kind::Document,
                name: "#document".to_owned(),
                value: String::new(),
                parent: None,
                children: Vec::new(),
                attrs: Vec::new(),
                empty: false,
            }],
            preserve: false,
        }
    }

    /// The record of `id`.
    pub(crate) fn rec(&self, id: usize) -> &Rec {
        self.recs.get(id).unwrap_or(&MISSING)
    }

    /// Returns the mutable record with the identifier.
    fn rec_mut(&mut self, id: usize) -> Option<&mut Rec> {
        self.recs.get_mut(id)
    }

    /// Sets the parent of the node.
    fn set_parent(&mut self, id: usize, parent: Option<usize>) {
        if let Some(rec) = self.rec_mut(id) {
            rec.parent = parent;
        }
    }

    /// Sets the value of the node.
    fn set_value(&mut self, id: usize, value: String) {
        if let Some(rec) = self.rec_mut(id) {
            rec.value = value;
        }
    }

    /// Takes the attributes of the node.
    fn take_attributes(&mut self, id: usize) -> Vec<usize> {
        self.rec_mut(id)
            .map(|rec| std::mem::take(&mut rec.attrs))
            .unwrap_or_default()
    }

    /// Inserts the child at the index of the parent.
    fn insert_child_at(&mut self, parent: usize, index: usize, child: usize) {
        if let Some(rec) = self.rec_mut(parent) {
            let at = index.min(rec.children.len());
            rec.children.insert(at, child);
            rec.empty = false;
        }
        self.set_parent(child, Some(parent));
    }

    /// Sets whether the element is empty.
    fn set_empty(&mut self, id: usize, empty: bool) {
        if let Some(rec) = self.rec_mut(id) {
            rec.empty = empty;
        }
    }

    /// Links the child to the parent.
    fn link_child(&mut self, parent: usize, child: usize) {
        self.set_parent(child, Some(parent));
        if let Some(rec) = self.rec_mut(parent) {
            rec.children.push(child);
        }
    }

    /// Links the attribute to the element.
    fn link_attribute(&mut self, element: usize, attribute: usize) {
        self.set_parent(attribute, Some(element));
        if let Some(rec) = self.rec_mut(element) {
            rec.attrs.push(attribute);
        }
    }

    /// Adds a node of the kind with the name and the value and returns its identifier.
    fn add(&mut self, kind: Kind, name: &str, value: &str) -> usize {
        self.recs.push(Rec {
            kind,
            name: name.to_owned(),
            value: value.to_owned(),
            parent: None,
            children: Vec::new(),
            attrs: Vec::new(),
            empty: kind == Kind::Element,
        });
        self.recs.len() - 1
    }

    /// Attaches the child to the parent.
    fn attach(&mut self, parent: usize, child: usize) {
        self.link_child(parent, child);
        self.set_empty(parent, false);
    }

    /// Removes all children of the node.
    fn clear_children(&mut self, id: usize) {
        let removed: Vec<usize> = self
            .rec_mut(id)
            .map(|rec| std::mem::take(&mut rec.children))
            .unwrap_or_default();
        for child in removed {
            self.set_parent(child, None);
        }
    }

    /// The string value of a node: the text of everything below an element
    /// or the document, the content of other nodes.
    pub(crate) fn string_value(&self, id: usize) -> String {
        let rec = self.rec(id);
        match rec.kind {
            Kind::Document | Kind::Element => {
                let mut out = String::new();
                self.collect_text(id, &mut out);
                out
            }
            _ => rec.value.clone(),
        }
    }

    /// Collects the text of the node and its descendants.
    fn collect_text(&self, id: usize, out: &mut String) {
        for child in &self.rec(id).children {
            let rec = self.rec(*child);
            match rec.kind {
                Kind::Text | Kind::CData => out.push_str(&rec.value),
                Kind::Element => self.collect_text(*child, out),
                _ => {}
            }
        }
    }

    /// The topmost ancestor of a node.
    pub(crate) fn root_of(&self, id: usize) -> usize {
        let mut current = id;
        while let Some(parent) = self.rec(current).parent {
            current = parent;
        }
        current
    }

    /// Nodes below `id` in document order, without attributes.
    pub(crate) fn descendants(&self, id: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack: Vec<usize> = self.rec(id).children.iter().rev().copied().collect();
        while let Some(next) = stack.pop() {
            out.push(next);
            stack.extend(self.rec(next).children.iter().rev().copied());
        }
        out
    }

    /// Ancestors of a node, nearest first.
    pub(crate) fn ancestors(&self, id: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut current = id;
        while let Some(parent) = self.rec(current).parent {
            out.push(parent);
            current = parent;
        }
        out
    }

    /// Siblings after (`after`) or before a node, in document order.
    pub(crate) fn siblings(&self, id: usize, after: bool) -> Vec<usize> {
        let rec = self.rec(id);
        if rec.kind == Kind::Attribute {
            return Vec::new();
        }
        let Some(parent) = rec.parent else {
            return Vec::new();
        };
        let list = &self.rec(parent).children;
        let Some(index) = list.iter().position(|c| *c == id) else {
            return Vec::new();
        };
        if after {
            list.get(index + 1..).unwrap_or_default().to_vec()
        } else {
            list.get(..index).unwrap_or_default().to_vec()
        }
    }

    /// Sort key of document order.
    pub(crate) fn order_key(&self, id: usize) -> Vec<usize> {
        let mut key = Vec::new();
        let mut current = id;
        while let Some(parent) = self.rec(current).parent {
            let rec = self.rec(current);
            if rec.kind == Kind::Attribute {
                let index = self
                    .rec(parent)
                    .attrs
                    .iter()
                    .position(|a| *a == current)
                    .unwrap_or(0);
                key.push(index);
                key.push(0);
            } else {
                let index = self
                    .rec(parent)
                    .children
                    .iter()
                    .position(|c| *c == current)
                    .unwrap_or(0);
                key.push(index);
                key.push(1);
            }
            current = parent;
        }
        key.reverse();
        key
    }

    /// Sorts nodes into document order and removes duplicates.
    pub(crate) fn sort_unique(&self, mut nodes: Vec<usize>) -> Vec<usize> {
        nodes.sort_by(|a, b| xpath::document_order(self, *a, *b));
        nodes.dedup();
        nodes
    }

    /// Returns whether the node is the ancestor or lies below it.
    fn is_inside(&self, node: usize, ancestor: usize) -> bool {
        node == ancestor || self.ancestors(node).contains(&ancestor)
    }

    /// Detaches the node from its parent.
    fn detach(&mut self, id: usize) {
        let Some(parent) = self.rec(id).parent else {
            return;
        };
        let is_attribute = self.rec(id).kind == Kind::Attribute;
        if let Some(owner) = self.rec_mut(parent) {
            if is_attribute {
                owner.attrs.retain(|a| *a != id);
            } else {
                owner.children.retain(|c| *c != id);
            }
        }
        self.set_parent(id, None);
    }

    /// Returns the attribute of the element with the name when it exists.
    fn find_attribute(&self, element: usize, name: &str) -> Option<usize> {
        self.rec(element)
            .attrs
            .iter()
            .copied()
            .find(|a| self.rec(*a).name == name)
    }

    /// Sets the attribute of the element to the value, adding it when it does not exist.
    fn set_attribute(&mut self, element: usize, name: &str, value: &str) {
        match self.find_attribute(element, name) {
            Some(existing) => {
                if let Some(rec) = self.rec_mut(existing) {
                    rec.value = value.to_owned();
                }
            }
            None => {
                let attribute = self.add(Kind::Attribute, name, value);
                self.link_attribute(element, attribute);
            }
        }
    }

    /// Copies the subtree of `id` of `source` into this tree; the copy has no
    /// parent.
    fn copy_from(&mut self, source: &Tree, id: usize, deep: bool) -> usize {
        let original = source.rec(id);
        let copy = self.add(original.kind, &original.name, &original.value);
        self.set_empty(copy, original.empty);
        for attribute in &original.attrs {
            let source_attr = source.rec(*attribute);
            let new_attr = self.add(Kind::Attribute, &source_attr.name, &source_attr.value);
            self.link_attribute(copy, new_attr);
        }
        if deep {
            for child in &original.children {
                let new_child = self.copy_from(source, *child, true);
                self.link_child(copy, new_child);
            }
        }
        copy
    }

    /// Clones the node, optionally with its descendants.
    fn clone_node(&mut self, id: usize, deep: bool) -> usize {
        let original = self.rec(id).clone();
        let copy = self.add(original.kind, &original.name, &original.value);
        self.set_empty(copy, original.empty);
        for attribute in &original.attrs {
            let name = self.rec(*attribute).name.clone();
            let value = self.rec(*attribute).value.clone();
            let new_attr = self.add(Kind::Attribute, &name, &value);
            self.link_attribute(copy, new_attr);
        }
        if deep {
            for child in &original.children {
                let new_child = self.clone_node(*child, true);
                self.link_child(copy, new_child);
            }
        }
        copy
    }

    /// The namespace URI of an element or attribute, from the `xmlns`
    /// declarations in scope.
    fn namespace_of(&self, id: usize) -> String {
        let rec = self.rec(id);
        if !matches!(rec.kind, Kind::Element | Kind::Attribute) {
            return String::new();
        }
        let (prefix, _) = split_name(&rec.name);
        if rec.kind == Kind::Attribute && prefix.is_empty() {
            return String::new();
        }
        let wanted = if prefix.is_empty() {
            "xmlns".to_owned()
        } else {
            format!("xmlns:{prefix}")
        };
        let mut current = if rec.kind == Kind::Attribute {
            rec.parent
        } else {
            Some(id)
        };
        while let Some(node) = current {
            if let Some(found) = self.find_attribute(node, &wanted) {
                return self.rec(found).value.clone();
            }
            current = self.rec(node).parent;
        }
        String::new()
    }

    /// Writes the children of the node.
    fn write_children(&self, id: usize, out: &mut String, level: Option<usize>) {
        for child in &self.rec(id).children {
            self.write(*child, out, level);
        }
    }

    /// Writes the node.
    fn write(&self, id: usize, out: &mut String, level: Option<usize>) {
        let rec = self.rec(id);
        match rec.kind {
            Kind::Document => {
                let nl = new_line();
                let mut first = true;
                for child in &rec.children {
                    if !first && level.is_some() {
                        out.push_str(nl);
                    }
                    first = false;
                    self.write(*child, out, level);
                }
            }
            Kind::Declaration => {
                out.push_str("<?xml ");
                out.push_str(&rec.value);
                out.push_str("?>");
            }
            Kind::Instruction => {
                out.push_str("<?");
                out.push_str(&rec.name);
                if !rec.value.is_empty() {
                    out.push(' ');
                    out.push_str(&rec.value);
                }
                out.push_str("?>");
            }
            Kind::Comment => {
                out.push_str("<!--");
                out.push_str(&rec.value);
                out.push_str("-->");
            }
            Kind::CData => {
                out.push_str("<![CDATA[");
                out.push_str(&rec.value);
                out.push_str("]]>");
            }
            Kind::Text => out.push_str(&escape_text(&rec.value)),
            Kind::Attribute => {
                out.push_str(&rec.name);
                out.push_str("=\"");
                out.push_str(&escape_attribute(&rec.value));
                out.push('"');
            }
            Kind::Element => self.write_element(id, out, level),
        }
    }

    /// Writes the element with its attributes and children.
    fn write_element(&self, id: usize, out: &mut String, level: Option<usize>) {
        let rec = self.rec(id);
        out.push('<');
        out.push_str(&rec.name);
        for attribute in &rec.attrs {
            out.push(' ');
            self.write(*attribute, out, None);
        }
        if rec.children.is_empty() {
            if rec.empty {
                out.push_str(" />");
            } else {
                out.push_str("></");
                out.push_str(&rec.name);
                out.push('>');
            }
            return;
        }
        out.push('>');
        let mixed = rec
            .children
            .iter()
            .any(|c| matches!(self.rec(*c).kind, Kind::Text | Kind::CData));
        match level {
            Some(depth) if !mixed => {
                let nl = new_line();
                for child in &rec.children {
                    out.push_str(nl);
                    out.push_str(&"  ".repeat(depth + 1));
                    self.write(*child, out, Some(depth + 1));
                }
                out.push_str(nl);
                out.push_str(&"  ".repeat(depth));
            }
            _ => self.write_children(id, out, None),
        }
        out.push_str("</");
        out.push_str(&rec.name);
        out.push('>');
    }

    /// The XML of a node, with its own tags.
    pub(crate) fn outer_xml(&self, id: usize, indent: bool) -> String {
        let mut out = String::new();
        self.write(id, &mut out, if indent { Some(0) } else { None });
        out
    }

    /// The XML of the children of a node.
    pub(crate) fn inner_xml(&self, id: usize) -> String {
        let rec = self.rec(id);
        match rec.kind {
            Kind::Element | Kind::Document => {
                let mut out = String::new();
                self.write_children(id, &mut out, None);
                out
            }
            Kind::Attribute | Kind::Text => escape_text(&rec.value),
            _ => rec.value.clone(),
        }
    }

    /// Replaces the content of the document with the parsed `text`.
    pub(crate) fn load(&mut self, text: &str) -> Result<(), XmlFailure> {
        let mut staging = Tree::new();
        staging.preserve = self.preserve;
        staging.parse_into(text)?;
        self.clear_children(0);
        let tops: Vec<usize> = staging.rec(0).children.clone();
        for top in tops {
            let copy = self.copy_from(&staging, top, true);
            self.attach(0, copy);
        }
        Ok(())
    }

    /// Parses the text into the tree.
    fn parse_into(&mut self, text: &str) -> Result<(), XmlFailure> {
        let mut cur = Cursor { text, at: 0 };
        if text.starts_with('\u{feff}') {
            cur.at = '\u{feff}'.len_utf8();
        }
        let mut open: Vec<usize> = vec![0];
        let mut opened_at: Vec<usize> = vec![0];
        let mut have_root = false;
        while cur.at < text.len() {
            if cur.starts("<?") {
                let Some(offset) = cur.rest()[2..].find("?>") else {
                    return cur.fail("Unexpected end of file has occurred.");
                };
                let end = offset + 2;
                let body = cur.rest()[2..end].to_owned();
                let (target, data) = match body.find(char::is_whitespace) {
                    Some(split) => (body[..split].to_owned(), body[split..].trim().to_owned()),
                    None => (body.clone(), String::new()),
                };
                let parent = innermost(&open);
                if target.eq_ignore_ascii_case("xml") {
                    let id = self.add(Kind::Declaration, "xml", &data);
                    self.attach(parent, id);
                } else {
                    let id = self.add(Kind::Instruction, &target, &data);
                    self.attach(parent, id);
                }
                cur.at += end + 2;
            } else if cur.starts("<!--") {
                let Some(offset) = cur.rest()[4..].find("-->") else {
                    return cur.fail("Unexpected end of file has occurred.");
                };
                let end = offset + 4;
                let value = cur.rest()[4..end].to_owned();
                let id = self.add(Kind::Comment, "#comment", &value);
                self.attach(innermost(&open), id);
                cur.at += end + 3;
            } else if cur.starts("<![CDATA[") {
                if open.len() == 1 {
                    return cur.fail("Data at the root level is invalid.");
                }
                let Some(offset) = cur.rest()[9..].find("]]>") else {
                    return cur.fail("Unexpected end of file has occurred.");
                };
                let end = offset + 9;
                let value = cur.rest()[9..end].to_owned();
                let id = self.add(Kind::CData, "#cdata-section", &value);
                self.attach(innermost(&open), id);
                cur.at += end + 3;
            } else if cur.starts("<!DOCTYPE") || cur.starts("<!doctype") {
                let mut depth = 0usize;
                let mut consumed = 0usize;
                let mut closed = false;
                for (offset, c) in cur.rest().char_indices() {
                    match c {
                        '[' => depth += 1,
                        ']' => depth = depth.saturating_sub(1),
                        '>' if depth == 0 => {
                            consumed = offset + 1;
                            closed = true;
                            break;
                        }
                        _ => {}
                    }
                }
                if !closed {
                    return cur.fail("Unexpected end of file has occurred.");
                }
                cur.at += consumed;
            } else if cur.starts("</") {
                let Some(end) = cur.rest().find('>') else {
                    return cur.fail("Unexpected end of file has occurred.");
                };
                let name = cur.rest()[2..end].trim().to_owned();
                if open.len() == 1 {
                    return cur.fail(&format!("Unexpected end tag '{name}'."));
                }
                let top = innermost(&open);
                if self.rec(top).name != name {
                    let start_offset = innermost(&opened_at);
                    let before = &text[..start_offset];
                    let line = before.matches('\n').count() + 1;
                    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
                    return cur.fail(&format!(
                        "The '{}' start tag on line {line} position {column} does not match the end tag of '{name}'.",
                        self.rec(top).name
                    ));
                }
                open.pop();
                opened_at.pop();
                cur.at += end + 1;
            } else if cur.starts("<") {
                let tag_start = cur.at;
                cur.at += 1;
                let Some(name) = cur.read_name() else {
                    return cur.fail("Name cannot begin with the character.");
                };
                let parent = innermost(&open);
                if parent == 0 && have_root {
                    return cur.fail("There are multiple root elements.");
                }
                let element = self.add(Kind::Element, &name, "");
                self.attach(parent, element);
                if parent == 0 {
                    have_root = true;
                }
                loop {
                    cur.skip_space();
                    if cur.starts("/>") {
                        cur.at += 2;
                        self.set_empty(element, true);
                        break;
                    }
                    if cur.starts(">") {
                        cur.at += 1;
                        self.set_empty(element, false);
                        open.push(element);
                        opened_at.push(tag_start);
                        break;
                    }
                    if cur.at >= text.len() {
                        return cur.fail("Unexpected end of file has occurred.");
                    }
                    let Some(attribute) = cur.read_name() else {
                        return cur.fail("Name cannot begin with the character.");
                    };
                    cur.skip_space();
                    if !cur.starts("=") {
                        return cur.fail(&format!(
                            "'{attribute}' is an unexpected token. The expected token is '='."
                        ));
                    }
                    cur.at += 1;
                    cur.skip_space();
                    let quote = cur.rest().chars().next();
                    let Some(quote @ ('"' | '\'')) = quote else {
                        return cur.fail(
                            "'=' is an unexpected token. The expected token is '\"' or '''.",
                        );
                    };
                    cur.at += 1;
                    let Some(end) = cur.rest().find(quote) else {
                        return cur.fail("Unexpected end of file has occurred.");
                    };
                    let raw = cur.rest()[..end].to_owned();
                    let value = match decode_entities(&raw) {
                        Ok(decoded) => decoded,
                        Err(message) => return cur.fail(&message),
                    };
                    if self.find_attribute(element, &attribute).is_some() {
                        return cur.fail(&format!("'{attribute}' is a duplicate attribute name."));
                    }
                    self.set_attribute(element, &attribute, &value);
                    cur.at += end + 1;
                }
            } else {
                let end = cur.rest().find('<').unwrap_or(cur.rest().len());
                let raw = cur.rest()[..end].to_owned();
                let parent = innermost(&open);
                if parent == 0 {
                    if !raw.trim().is_empty() {
                        return cur.fail("Data at the root level is invalid.");
                    }
                } else {
                    let decoded = match decode_entities(&raw) {
                        Ok(decoded) => decoded,
                        Err(message) => return cur.fail(&message),
                    };
                    if self.preserve || !decoded.trim().is_empty() {
                        let id = self.add(Kind::Text, "#text", &decoded);
                        self.attach(parent, id);
                    }
                }
                cur.at += end;
            }
        }
        if open.len() > 1 {
            let names: Vec<String> = open
                .get(1..)
                .unwrap_or_default()
                .iter()
                .rev()
                .map(|id| self.rec(*id).name.clone())
                .collect();
            return cur.fail(&format!(
                "Unexpected end of file has occurred. The following elements are not closed: {}.",
                names.join(", ")
            ));
        }
        if !have_root {
            return cur.fail("Root element is missing.");
        }
        Ok(())
    }
}

/// Splits the name into the prefix and the local part.
fn split_name(name: &str) -> (&str, &str) {
    match name.split_once(':') {
        Some((prefix, local)) => (prefix, local),
        None => ("", name),
    }
}

/// Builds the XML error with the message.
fn xml_error(message: &str) -> RuntimeError {
    RuntimeError::new("System.Xml.XmlException", message)
}

/// Builds the XPath error with the message.
fn xpath_error(message: &str) -> RuntimeError {
    RuntimeError::new("System.Xml.XPath.XPathException", message)
}

/// Builds the error that reports an invalid operation on the node.
fn invalid_node(message: &str) -> RuntimeError {
    RuntimeError::invalid_operation(message)
}

/// Handle to one node.
pub(crate) struct NodeData {
    tree: Shared,
    id: usize,
}

/// A fixed list of nodes: `XmlNodeList` or `XmlAttributeCollection`.
pub(crate) struct ListData {
    tree: Shared,
    ids: Vec<usize>,
}

/// Returns the type name of the node kind.
fn type_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Document => "System.Xml.XmlDocument",
        Kind::Element => "System.Xml.XmlElement",
        Kind::Attribute => "System.Xml.XmlAttribute",
        Kind::Text => "System.Xml.XmlText",
        Kind::CData => "System.Xml.XmlCDataSection",
        Kind::Comment => "System.Xml.XmlComment",
        Kind::Declaration => "System.Xml.XmlDeclaration",
        Kind::Instruction => "System.Xml.XmlProcessingInstruction",
    }
}

/// Builds the node value for the identifier.
fn node_value(tree: &Shared, id: usize) -> ValueResult {
    let kind = tree.lock().rec(id).kind;
    make(
        type_name(kind),
        NodeData {
            tree: tree.clone(),
            id,
        },
    )
}

/// Builds the list value of the nodes.
fn list_value(tree: &Shared, ids: Vec<usize>, attributes: bool) -> ValueResult {
    make(
        if attributes {
            "System.Xml.XmlAttributeCollection"
        } else {
            "System.Xml.XmlNodeList"
        },
        ListData {
            tree: tree.clone(),
            ids,
        },
    )
}

/// Builds the values of the nodes.
fn node_values(tree: &Shared, ids: &[usize]) -> Result<Vec<Value>, RuntimeError> {
    ids.iter().map(|id| node_value(tree, *id)).collect()
}

/// The text a script sees for a child reached through the adapter: the text
/// itself when the element holds only text, the element otherwise.
fn adapted(tree: &Shared, id: usize) -> ValueResult {
    let text = {
        let guard = tree.lock();
        let rec = guard.rec(id);
        match rec.children.as_slice() {
            [only]
                if rec.kind == Kind::Element
                    && matches!(guard.rec(*only).kind, Kind::Text | Kind::CData) =>
            {
                Some(guard.rec(*only).value.clone())
            }
            _ => None,
        }
    };
    match text {
        Some(found) => Ok(Value::string(found)),
        None => node_value(tree, id),
    }
}

/// Returns the tree and the identifier held by the node value.
fn handle(value: &Value) -> Option<(&Shared, usize)> {
    state_of::<NodeData>(value).map(|d| (&d.tree, d.id))
}

/// Returns the tree and the identifier of the node argument for the parameter.
fn node_arg<'a>(value: &'a Value, param: &str) -> Result<(&'a Shared, usize), RuntimeError> {
    if value.is_null() {
        return Err(arg_null(param));
    }
    handle(value).ok_or_else(|| {
        RuntimeError::argument(format!("The argument '{param}' is not an XML node."))
    })
}

/// Converts the load failure into the runtime error.
fn load_error(failure: XmlFailure) -> RuntimeError {
    xml_error(&failure.message)
}

/// Parses `text` into a new document.
pub(crate) fn parse_document(text: &str) -> ValueResult {
    let shared: Shared = Arc::new(Mutex::new(Tree::new()));
    shared.lock().load(text).map_err(load_error)?;
    node_value(&shared, 0)
}

/// Returns the name of the node.
fn display_name(tree: &Tree, id: usize) -> String {
    tree.rec(id).name.clone()
}

/// Returns the local part of the name.
fn local_part(name: &str) -> String {
    split_name(name).1.to_owned()
}

/// Returns the prefix of the name.
fn prefix_part(name: &str) -> String {
    split_name(name).0.to_owned()
}

/// Inserts the child value into the parent.
fn insert_child(
    target: &Shared,
    parent: usize,
    child_value: &Value,
    position: Insert<'_>,
) -> ValueResult {
    let (child_tree, child) = node_arg(child_value, "newChild")?;
    if !Arc::ptr_eq(target, child_tree) {
        return Err(RuntimeError::argument(
            "The node to be inserted is from a different document context.",
        ));
    }
    {
        let mut tree = target.lock();
        if matches!(tree.rec(child).kind, Kind::Attribute | Kind::Document) {
            return Err(invalid_node(
                "The specified node cannot be inserted as the valid child of this node, because the specified node is the wrong type.",
            ));
        }
        if !matches!(tree.rec(parent).kind, Kind::Element | Kind::Document) {
            return Err(invalid_node("This node does not support child nodes."));
        }
        if tree.is_inside(parent, child) {
            return Err(invalid_node(
                "The specified node cannot be inserted as the valid child of this node, because the specified node is a parent of this node.",
            ));
        }
        let anchor = match position {
            Insert::Before(reference) | Insert::After(reference) => {
                let reference_id = match reference {
                    Some((reference_tree, reference_id)) => {
                        if !Arc::ptr_eq(target, reference_tree) {
                            return Err(RuntimeError::argument(
                                "The reference node is not a child of this node.",
                            ));
                        }
                        Some(reference_id)
                    }
                    None => None,
                };
                if let Some(found) = reference_id
                    && tree.rec(found).parent != Some(parent)
                {
                    return Err(RuntimeError::argument(
                        "The reference node is not a child of this node.",
                    ));
                }
                reference_id
            }
            _ => None,
        };
        tree.detach(child);
        let index = match (position, anchor) {
            (Insert::Prepend, _) => 0,
            (Insert::Append, _) | (Insert::Before(_) | Insert::After(_), None) => {
                tree.rec(parent).children.len()
            }
            (Insert::Before(_), Some(found)) => tree
                .rec(parent)
                .children
                .iter()
                .position(|c| *c == found)
                .unwrap_or(0),
            (Insert::After(_), Some(found)) => tree
                .rec(parent)
                .children
                .iter()
                .position(|c| *c == found)
                .map_or(0, |at| at + 1),
        };
        tree.insert_child_at(parent, index, child);
    }
    Ok(child_value.clone())
}

#[derive(Clone, Copy)]
enum Insert<'a> {
    Append,
    Prepend,
    Before(Option<(&'a Shared, usize)>),
    After(Option<(&'a Shared, usize)>),
}

/// Sets the inner text of the node.
fn set_inner_text(tree: &mut Tree, id: usize, text: &str) {
    match tree.rec(id).kind {
        Kind::Element | Kind::Document => {
            tree.clear_children(id);
            if !text.is_empty() {
                let node = tree.add(Kind::Text, "#text", text);
                tree.attach(id, node);
            }
            tree.set_empty(id, false);
        }
        _ => tree.set_value(id, text.to_owned()),
    }
}

/// Sets the inner XML of the node from the fragment.
fn set_inner_xml(tree: &mut Tree, id: usize, fragment: &str) -> Result<(), RuntimeError> {
    let mut scratch = Tree::new();
    scratch.preserve = true;
    scratch
        .parse_into(&format!("<r>{fragment}</r>"))
        .map_err(load_error)?;
    let wrapper = scratch.rec(0).children.first().copied().unwrap_or(0);
    tree.clear_children(id);
    let pieces: Vec<usize> = scratch.rec(wrapper).children.clone();
    for piece in pieces {
        let copy = tree.copy_from(&scratch, piece, true);
        tree.attach(id, copy);
    }
    tree.set_empty(id, false);
    Ok(())
}

/// Returns the elements with the name below the root.
fn elements_named(tree: &Tree, root: usize, name: &str) -> Vec<usize> {
    tree.descendants(root)
        .into_iter()
        .filter(|id| {
            let rec = tree.rec(*id);
            rec.kind == Kind::Element && (name == "*" || rec.name == name)
        })
        .collect()
}

/// Returns the label of the node kind.
fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Document => "#document",
        Kind::Element => "",
        Kind::Attribute => "",
        Kind::Text => "#text",
        Kind::CData => "#cdata-section",
        Kind::Comment => "#comment",
        Kind::Declaration => "xml",
        Kind::Instruction => "",
    }
}

/// Returns the number of the node kind.
fn node_type_number(kind: Kind) -> i128 {
    match kind {
        Kind::Element => 1,
        Kind::Attribute => 2,
        Kind::Text => 3,
        Kind::CData => 4,
        Kind::Instruction => 7,
        Kind::Comment => 8,
        Kind::Document => 9,
        Kind::Declaration => 17,
    }
}

/// Returns the children of the node with the name.
fn find_member_children(tree: &Tree, id: usize, name: &str) -> Vec<usize> {
    let rec = tree.rec(id);
    let exact: Vec<usize> = rec
        .children
        .iter()
        .copied()
        .filter(|c| tree.rec(*c).kind == Kind::Element && tree.rec(*c).name == name)
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let wanted = fold_case(name);
    rec.children
        .iter()
        .copied()
        .filter(|c| tree.rec(*c).kind == Kind::Element && fold_case(&tree.rec(*c).name) == wanted)
        .collect()
}

/// Returns the attribute of the node with the name when it exists.
fn find_member_attribute(tree: &Tree, id: usize, name: &str) -> Option<usize> {
    tree.find_attribute(id, name).or_else(|| {
        let wanted = fold_case(name);
        tree.rec(id)
            .attrs
            .iter()
            .copied()
            .find(|a| fold_case(&tree.rec(*a).name) == wanted)
    })
}

/// Returns the member of the node through the adapter.
fn adapter_get(shared: &Shared, id: usize, name: &str) -> MemberResult {
    let (children, attribute) = {
        let tree = shared.lock();
        if !matches!(tree.rec(id).kind, Kind::Element | Kind::Document) {
            return Ok(None);
        }
        (
            find_member_children(&tree, id, name),
            find_member_attribute(&tree, id, name),
        )
    };
    match children.len() {
        0 => match attribute {
            Some(found) => {
                let value = shared.lock().rec(found).value.clone();
                Ok(Some(Value::string(value)))
            }
            None => Ok(None),
        },
        1 => Ok(Some(adapted(
            shared,
            children.first().copied().unwrap_or(0),
        )?)),
        _ => {
            let mut items = Vec::with_capacity(children.len());
            for child in children {
                items.push(adapted(shared, child)?);
            }
            Ok(Some(Value::array(items)))
        }
    }
}

/// `XmlDocument`, `XmlElement`, `XmlAttribute`, `XmlText` and the other node
/// types share this module.
pub(crate) struct XmlModule;

impl XmlModule {
    /// Returns the property of the node with the name.
    fn node_property(data: &NodeData, name: &str) -> MemberResult {
        let shared = &data.tree;
        let id = data.id;
        let (kind, rec_name, value) = {
            let tree = shared.lock();
            let rec = tree.rec(id);
            (rec.kind, rec.name.clone(), rec.value.clone())
        };
        let text_of = |f: &dyn Fn(&Tree) -> String| f(&shared.lock());
        let related = |pick: &dyn Fn(&Tree) -> Option<usize>| -> MemberResult {
            let found = pick(&shared.lock());
            match found {
                Some(node) => Ok(Some(node_value(shared, node)?)),
                None => Ok(Some(Value::Null)),
            }
        };
        match name {
            "name" => {
                let label = kind_label(kind);
                Ok(Some(Value::string(if label.is_empty() {
                    rec_name
                } else {
                    label.to_owned()
                })))
            }
            "localname" => {
                let label = kind_label(kind);
                Ok(Some(Value::string(if label.is_empty() {
                    local_part(&rec_name)
                } else {
                    label.to_owned()
                })))
            }
            "prefix" => Ok(Some(Value::string(prefix_part(&rec_name)))),
            "namespaceuri" => Ok(Some(Value::string(text_of(&|t| t.namespace_of(id))))),
            "innertext" => Ok(Some(Value::string(text_of(&|t| t.string_value(id))))),
            "innerxml" => Ok(Some(Value::string(text_of(&|t| t.inner_xml(id))))),
            "outerxml" => Ok(Some(Value::string(text_of(&|t| t.outer_xml(id, false))))),
            "value" | "data" => Ok(Some(match kind {
                Kind::Element | Kind::Document => Value::Null,
                _ => Value::string(value),
            })),
            "nodetype" => Ok(Some(crate::util::enum_value(
                "System.Xml.XmlNodeType",
                node_type_number(kind),
            ))),
            "haschildnodes" => Ok(Some(Value::Bool(
                !shared.lock().rec(id).children.is_empty(),
            ))),
            "isempty" => Ok(Some(Value::Bool(shared.lock().rec(id).empty))),
            "childnodes" => {
                let ids = shared.lock().rec(id).children.clone();
                Ok(Some(list_value(shared, ids, false)?))
            }
            "attributes" => {
                if kind == Kind::Element {
                    let ids = shared.lock().rec(id).attrs.clone();
                    Ok(Some(list_value(shared, ids, true)?))
                } else {
                    Ok(Some(Value::Null))
                }
            }
            "firstchild" => related(&|t| t.rec(id).children.first().copied()),
            "lastchild" => related(&|t| t.rec(id).children.last().copied()),
            "parentnode" | "ownerelement" => related(&|t| t.rec(id).parent),
            "nextsibling" => related(&|t| t.siblings(id, true).first().copied()),
            "previoussibling" => related(&|t| t.siblings(id, false).last().copied()),
            "ownerdocument" => Ok(Some(node_value(shared, 0)?)),
            "documentelement" => related(&|t| {
                t.rec(0)
                    .children
                    .iter()
                    .copied()
                    .find(|c| t.rec(*c).kind == Kind::Element)
            }),
            "preservewhitespace" => Ok(Some(Value::Bool(shared.lock().preserve))),
            "baseuri" => Ok(Some(Value::string(""))),
            "length" if matches!(kind, Kind::Text | Kind::CData | Kind::Comment) => Ok(Some(
                Value::Int32(i32::try_from(value.encode_utf16().count()).unwrap_or(i32::MAX)),
            )),
            "version" | "encoding" | "standalone" if kind == Kind::Declaration => {
                let key = name;
                let found = value
                    .split_whitespace()
                    .filter_map(|part| part.split_once('='))
                    .find(|(k, _)| k.eq_ignore_ascii_case(key))
                    .map(|(_, v)| v.trim_matches(['"', '\'']).to_owned())
                    .unwrap_or_default();
                Ok(Some(Value::string(found)))
            }
            _ => adapter_get(shared, id, name),
        }
    }
}

impl Module for XmlModule {
    /// Constructs the XML object of the type from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], _cx: &mut dyn CallContext) -> ValueResult {
        if ty.entry.name == "System.Xml.XmlDocument" && args.is_empty() {
            let shared: Shared = Arc::new(Mutex::new(Tree::new()));
            return node_value(&shared, 0);
        }
        Err(no_ctor(&ty.name))
    }

    /// Converts the value to an XML object of the type.
    fn convert_from(&self, ty: &BclType, value: &Value, cx: &mut dyn CallContext) -> MemberResult {
        if ty.entry.name != "System.Xml.XmlDocument" {
            return Ok(None);
        }
        match value {
            Value::String(text) => Ok(Some(parse_document(text)?)),
            Value::Instance(_) if handle(value).is_none() => {
                let text = text_arg(cx, value);
                Ok(Some(parse_document(&text)?))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        if let Some(data) = obj.data::<NodeData>() {
            return XmlModule::node_property(data, name);
        }
        let Some(list) = obj.data::<ListData>() else {
            return Ok(None);
        };
        match name {
            "count" => Ok(Some(Value::Int32(
                i32::try_from(list.ids.len()).unwrap_or(i32::MAX),
            ))),
            "itemof" => Ok(None),
            _ => Ok(None),
        }
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(data) = obj.data::<NodeData>() else {
            return Ok(false);
        };
        let shared = &data.tree;
        let id = data.id;
        let kind = shared.lock().rec(id).kind;
        match name {
            "innertext" => {
                let text = text_arg(cx, &value);
                set_inner_text(&mut shared.lock(), id, &text);
                Ok(true)
            }
            "innerxml" => {
                let text = text_arg(cx, &value);
                set_inner_xml(&mut shared.lock(), id, &text)?;
                Ok(true)
            }
            "value" | "data" if kind != Kind::Element && kind != Kind::Document => {
                let text = text_arg(cx, &value);
                shared.lock().set_value(id, text);
                Ok(true)
            }
            "isempty" => {
                let flag = to_bool(cx, &value);
                shared.lock().set_empty(id, flag);
                Ok(true)
            }
            "preservewhitespace" => {
                let flag = to_bool(cx, &value);
                shared.lock().preserve = flag;
                Ok(true)
            }
            _ => {
                if !matches!(kind, Kind::Element | Kind::Document) {
                    return Ok(false);
                }
                let text = text_arg(cx, &value);
                let mut tree = shared.lock();
                let children = find_member_children(&tree, id, name);
                if let Some(first) = children.first() {
                    set_inner_text(&mut tree, *first, &text);
                    return Ok(true);
                }
                if let Some(attribute) = find_member_attribute(&tree, id, name) {
                    tree.set_value(attribute, text);
                    return Ok(true);
                }
                Ok(false)
            }
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        if let Some(list) = obj.data::<ListData>() {
            return list_call(list, name, args, cx);
        }
        let Some(data) = obj.data::<NodeData>() else {
            return Ok(None);
        };
        node_call(data, name, args, cx)
    }

    /// Returns the items that the object enumerates.
    fn obj_enumerate(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> Option<Vec<Value>> {
        let list = obj.data::<ListData>()?;
        node_values(&list.tree, &list.ids).ok()
    }

    /// Returns the item at the index.
    fn obj_index_get(
        &self,
        obj: &BclObject,
        index: &Value,
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(list) = obj.data::<ListData>() else {
            return Ok(None);
        };
        match index {
            Value::String(wanted) => {
                let found = {
                    let tree = list.tree.lock();
                    list.ids
                        .iter()
                        .copied()
                        .find(|id| tree.rec(*id).name == **wanted)
                };
                match found {
                    Some(id) => Ok(Some(node_value(&list.tree, id)?)),
                    None => Ok(Some(Value::Null)),
                }
            }
            other => {
                let position = to_usize(cx, other, "i")?;
                match list.ids.get(position) {
                    Some(id) => Ok(Some(node_value(&list.tree, *id)?)),
                    None => Ok(Some(Value::Null)),
                }
            }
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        if let Some(data) = obj.data::<NodeData>() {
            return data.tree.lock().string_value(data.id);
        }
        if let Some(list) = obj.data::<ListData>() {
            let tree = list.tree.lock();
            return list
                .ids
                .iter()
                .map(|id| tree.string_value(*id))
                .collect::<Vec<_>>()
                .join(" ");
        }
        obj.ty.name.clone()
    }

    /// Returns whether the object equals the other value.
    fn obj_equals(&self, obj: &BclObject, other: &Value, _cx: &mut dyn CallContext) -> bool {
        match (obj.data::<NodeData>(), handle(other)) {
            (Some(left), Some((tree, id))) => Arc::ptr_eq(&left.tree, tree) && left.id == id,
            _ => false,
        }
    }

    /// Returns the key under which the object is hashed.
    fn obj_hash_key(&self, obj: &BclObject) -> Option<String> {
        obj.data::<NodeData>()
            .map(|d| format!("xml:{:p}:{}", Arc::as_ptr(&d.tree), d.id))
    }

    /// Returns no static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        Vec::new()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "AppendChild",
                    "System.Xml.XmlNode AppendChild(System.Xml.XmlNode newChild)",
                ),
                (
                    "PrependChild",
                    "System.Xml.XmlNode PrependChild(System.Xml.XmlNode newChild)",
                ),
                (
                    "InsertBefore",
                    "System.Xml.XmlNode InsertBefore(System.Xml.XmlNode newChild, System.Xml.XmlNode refChild)",
                ),
                (
                    "InsertAfter",
                    "System.Xml.XmlNode InsertAfter(System.Xml.XmlNode newChild, System.Xml.XmlNode refChild)",
                ),
                (
                    "RemoveChild",
                    "System.Xml.XmlNode RemoveChild(System.Xml.XmlNode oldChild)",
                ),
                (
                    "ReplaceChild",
                    "System.Xml.XmlNode ReplaceChild(System.Xml.XmlNode newChild, System.Xml.XmlNode oldChild)",
                ),
                ("RemoveAll", "void RemoveAll()"),
                ("CloneNode", "System.Xml.XmlNode CloneNode(bool deep)"),
                (
                    "SelectNodes",
                    "System.Xml.XmlNodeList SelectNodes(string xpath)",
                ),
                (
                    "SelectSingleNode",
                    "System.Xml.XmlNode SelectSingleNode(string xpath)",
                ),
                ("GetAttribute", "string GetAttribute(string name)"),
                (
                    "SetAttribute",
                    "void SetAttribute(string name, string value)",
                ),
                ("HasAttribute", "bool HasAttribute(string name)"),
                ("RemoveAttribute", "void RemoveAttribute(string name)"),
                (
                    "GetAttributeNode",
                    "System.Xml.XmlAttribute GetAttributeNode(string name)",
                ),
                (
                    "GetElementsByTagName",
                    "System.Xml.XmlNodeList GetElementsByTagName(string name)",
                ),
                (
                    "CreateElement",
                    "System.Xml.XmlElement CreateElement(string name)",
                ),
                (
                    "CreateAttribute",
                    "System.Xml.XmlAttribute CreateAttribute(string name)",
                ),
                (
                    "CreateTextNode",
                    "System.Xml.XmlText CreateTextNode(string text)",
                ),
                (
                    "CreateComment",
                    "System.Xml.XmlComment CreateComment(string data)",
                ),
                (
                    "CreateCDataSection",
                    "System.Xml.XmlCDataSection CreateCDataSection(string data)",
                ),
                (
                    "CreateXmlDeclaration",
                    "System.Xml.XmlDeclaration CreateXmlDeclaration(string version, string encoding, string standalone)",
                ),
                (
                    "CreateProcessingInstruction",
                    "System.Xml.XmlProcessingInstruction CreateProcessingInstruction(string target, string data)",
                ),
                (
                    "ImportNode",
                    "System.Xml.XmlNode ImportNode(System.Xml.XmlNode node, bool deep)",
                ),
                ("LoadXml", "void LoadXml(string xml)"),
                ("Load", "void Load(string filename)"),
                ("Save", "void Save(string filename)"),
                ("Name", "string Name {get;}"),
                ("LocalName", "string LocalName {get;}"),
                ("InnerText", "string InnerText {get;set;}"),
                ("InnerXml", "string InnerXml {get;set;}"),
                ("OuterXml", "string OuterXml {get;}"),
                ("Value", "string Value {get;set;}"),
                ("NodeType", "System.Xml.XmlNodeType NodeType {get;}"),
                ("ChildNodes", "System.Xml.XmlNodeList ChildNodes {get;}"),
                (
                    "Attributes",
                    "System.Xml.XmlAttributeCollection Attributes {get;}",
                ),
                ("FirstChild", "System.Xml.XmlNode FirstChild {get;}"),
                ("LastChild", "System.Xml.XmlNode LastChild {get;}"),
                ("ParentNode", "System.Xml.XmlNode ParentNode {get;}"),
                ("NextSibling", "System.Xml.XmlNode NextSibling {get;}"),
                (
                    "PreviousSibling",
                    "System.Xml.XmlNode PreviousSibling {get;}",
                ),
                (
                    "OwnerDocument",
                    "System.Xml.XmlDocument OwnerDocument {get;}",
                ),
                (
                    "DocumentElement",
                    "System.Xml.XmlElement DocumentElement {get;}",
                ),
                ("HasChildNodes", "bool HasChildNodes {get;}"),
                ("IsEmpty", "bool IsEmpty {get;set;}"),
                ("PreserveWhitespace", "bool PreserveWhitespace {get;set;}"),
                ("Count", "int Count {get;}"),
                ("Item", "System.Xml.XmlNode Item(int index)"),
                (
                    "GetNamedItem",
                    "System.Xml.XmlNode GetNamedItem(string name)",
                ),
            ],
            false,
        )
    }
}

/// Calls the method with the name on the node list.
fn list_call(
    list: &ListData,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    match (name, args.len()) {
        ("item", 1) => {
            let position = to_usize(cx, &arg(args, 0), "index")?;
            match list.ids.get(position) {
                Some(id) => Ok(Some(node_value(&list.tree, *id)?)),
                None => Ok(Some(Value::Null)),
            }
        }
        ("getnameditem", 1) => {
            let wanted = text_arg(cx, &arg(args, 0));
            let found = {
                let tree = list.tree.lock();
                list.ids
                    .iter()
                    .copied()
                    .find(|id| tree.rec(*id).name == wanted)
            };
            match found {
                Some(id) => Ok(Some(node_value(&list.tree, id)?)),
                None => Ok(Some(Value::Null)),
            }
        }
        ("getenumerator", 0) => {
            let items = node_values(&list.tree, &list.ids)?;
            Ok(Some(Value::array(items)))
        }
        _ => Ok(None),
    }
}

/// The argument at `index` by reference, `$null` when it was not given.
fn arg_ref(args: &[Value], index: usize) -> &Value {
    args.get(index).unwrap_or(&Value::Null)
}

/// Calls the method with the name on the node.
fn node_call(
    data: &NodeData,
    name: &str,
    args: &[Value],
    cx: &mut dyn CallContext,
) -> MemberResult {
    let shared = &data.tree;
    let id = data.id;
    let kind = shared.lock().rec(id).kind;
    match (name, args.len()) {
        ("appendchild", 1) => Ok(Some(insert_child(
            shared,
            id,
            &arg(args, 0),
            Insert::Append,
        )?)),
        ("prependchild", 1) => Ok(Some(insert_child(
            shared,
            id,
            &arg(args, 0),
            Insert::Prepend,
        )?)),
        ("insertbefore", 2) => {
            let reference = if arg(args, 1).is_null() {
                None
            } else {
                Some(node_arg(arg_ref(args, 1), "refChild")?)
            };
            Ok(Some(insert_child(
                shared,
                id,
                &arg(args, 0),
                Insert::Before(reference),
            )?))
        }
        ("insertafter", 2) => {
            let reference = if arg(args, 1).is_null() {
                None
            } else {
                Some(node_arg(arg_ref(args, 1), "refChild")?)
            };
            Ok(Some(insert_child(
                shared,
                id,
                &arg(args, 0),
                Insert::After(reference),
            )?))
        }
        ("removechild", 1) => {
            let (tree, child) = node_arg(arg_ref(args, 0), "oldChild")?;
            if !Arc::ptr_eq(shared, tree) || shared.lock().rec(child).parent != Some(id) {
                return Err(RuntimeError::argument(
                    "The node to be removed is not a child of this node.",
                ));
            }
            shared.lock().detach(child);
            Ok(Some(arg(args, 0)))
        }
        ("replacechild", 2) => {
            let (old_tree, old) = node_arg(arg_ref(args, 1), "oldChild")?;
            if !Arc::ptr_eq(shared, old_tree) || shared.lock().rec(old).parent != Some(id) {
                return Err(RuntimeError::argument(
                    "The node to be replaced is not a child of this node.",
                ));
            }
            insert_child(
                shared,
                id,
                &arg(args, 0),
                Insert::Before(Some((old_tree, old))),
            )?;
            shared.lock().detach(old);
            Ok(Some(arg(args, 1)))
        }
        ("removeall", 0) => {
            let mut tree = shared.lock();
            tree.clear_children(id);
            let attributes: Vec<usize> = tree.take_attributes(id);
            for attribute in attributes {
                tree.set_parent(attribute, None);
            }
            Ok(Some(Value::AutomationNull))
        }
        ("clonenode", 1) => {
            let deep = to_bool(cx, &arg(args, 0));
            let copy = shared.lock().clone_node(id, deep);
            Ok(Some(node_value(shared, copy)?))
        }
        ("importnode", 2) => {
            let (source, source_id) = node_arg(arg_ref(args, 0), "node")?;
            let deep = to_bool(cx, &arg(args, 1));
            let copy = if Arc::ptr_eq(shared, source) {
                shared.lock().clone_node(source_id, deep)
            } else {
                let guard = source.lock();
                shared.lock().copy_from(&guard, source_id, deep)
            };
            Ok(Some(node_value(shared, copy)?))
        }
        ("selectnodes" | "selectsinglenode", 1) => {
            let expression = text_arg(cx, &arg(args, 0));
            let found = {
                let tree = shared.lock();
                xpath::select(&tree, id, &expression)
            };
            let ids = found.map_err(|message| xpath_error(&message))?;
            if name == "selectsinglenode" {
                return match ids.first() {
                    Some(first) => Ok(Some(node_value(shared, *first)?)),
                    None => Ok(Some(Value::Null)),
                };
            }
            Ok(Some(list_value(shared, ids, false)?))
        }
        ("getelementsbytagname", 1) => {
            let wanted = text_arg(cx, &arg(args, 0));
            let ids = elements_named(&shared.lock(), id, &wanted);
            Ok(Some(list_value(shared, ids, false)?))
        }
        ("getattribute", 1) => {
            let wanted = text_arg(cx, &arg(args, 0));
            let tree = shared.lock();
            Ok(Some(Value::string(
                tree.find_attribute(id, &wanted)
                    .map(|a| tree.rec(a).value.clone())
                    .unwrap_or_default(),
            )))
        }
        ("hasattribute", 1) => {
            let wanted = text_arg(cx, &arg(args, 0));
            Ok(Some(Value::Bool(
                shared.lock().find_attribute(id, &wanted).is_some(),
            )))
        }
        ("setattribute", 2) if kind == Kind::Element => {
            let (key, value) = (text_arg(cx, &arg(args, 0)), text_arg(cx, &arg(args, 1)));
            shared.lock().set_attribute(id, &key, &value);
            Ok(Some(Value::AutomationNull))
        }
        ("removeattribute", 1) => {
            let wanted = text_arg(cx, &arg(args, 0));
            let mut tree = shared.lock();
            if let Some(found) = tree.find_attribute(id, &wanted) {
                tree.detach(found);
            }
            Ok(Some(Value::AutomationNull))
        }
        ("getattributenode", 1) => {
            let wanted = text_arg(cx, &arg(args, 0));
            let found = shared.lock().find_attribute(id, &wanted);
            match found {
                Some(attribute) => Ok(Some(node_value(shared, attribute)?)),
                None => Ok(Some(Value::Null)),
            }
        }
        ("setattributenode", 1) => {
            let (tree, attribute) = node_arg(arg_ref(args, 0), "newAttr")?;
            if !Arc::ptr_eq(shared, tree) || shared.lock().rec(attribute).kind != Kind::Attribute {
                return Err(RuntimeError::argument(
                    "The attribute is not from this document.",
                ));
            }
            let mut guard = shared.lock();
            let key = display_name(&guard, attribute);
            if let Some(existing) = guard.find_attribute(id, &key) {
                guard.detach(existing);
            }
            guard.detach(attribute);
            guard.link_attribute(id, attribute);
            Ok(Some(arg(args, 0)))
        }
        ("createelement", 1 | 2) | ("createattribute", 1 | 2) => {
            let qualified = text_arg(cx, &arg(args, 0));
            if qualified.is_empty() {
                return Err(RuntimeError::argument(
                    "The empty string '' is not a valid name.",
                ));
            }
            let created = if name == "createelement" {
                Kind::Element
            } else {
                Kind::Attribute
            };
            let node = shared.lock().add(created, &qualified, "");
            Ok(Some(node_value(shared, node)?))
        }
        ("createtextnode" | "createcomment" | "createcdatasection", 1) => {
            let text = text_arg(cx, &arg(args, 0));
            let (created, label) = match name {
                "createtextnode" => (Kind::Text, "#text"),
                "createcomment" => (Kind::Comment, "#comment"),
                _ => (Kind::CData, "#cdata-section"),
            };
            let node = shared.lock().add(created, label, &text);
            Ok(Some(node_value(shared, node)?))
        }
        ("createprocessinginstruction", 2) => {
            let (target, text) = (text_arg(cx, &arg(args, 0)), text_arg(cx, &arg(args, 1)));
            let node = shared.lock().add(Kind::Instruction, &target, &text);
            Ok(Some(node_value(shared, node)?))
        }
        ("createxmldeclaration", 3) => {
            let version = text_arg(cx, &arg(args, 0));
            let encoding = text_arg(cx, &arg(args, 1));
            let standalone = text_arg(cx, &arg(args, 2));
            let mut text = format!("version=\"{version}\"");
            if !encoding.is_empty() {
                text.push_str(&format!(" encoding=\"{encoding}\""));
            }
            if !standalone.is_empty() {
                text.push_str(&format!(" standalone=\"{standalone}\""));
            }
            let node = shared.lock().add(Kind::Declaration, "xml", &text);
            Ok(Some(node_value(shared, node)?))
        }
        ("loadxml", 1) if kind == Kind::Document => {
            let text = text_arg(cx, &arg(args, 0));
            shared.lock().load(&text).map_err(load_error)?;
            Ok(Some(Value::AutomationNull))
        }
        ("load", 1) if kind == Kind::Document => {
            let target = match &arg(args, 0) {
                Value::String(path) => fs_path(cx, path),
                _ => return Err(not_supported("Only a file name can be loaded.")),
            };
            let bytes = read_file_bytes(&target)?;
            let text = String::from_utf8_lossy(&bytes).into_owned();
            shared.lock().load(&text).map_err(load_error)?;
            Ok(Some(Value::AutomationNull))
        }
        ("save", 1) if kind == Kind::Document => {
            let target = match &arg(args, 0) {
                Value::String(path) => fs_path(cx, path),
                _ => return Err(not_supported("Only a file name can be saved to.")),
            };
            let text = {
                let tree = shared.lock();
                let mut rendered = tree.outer_xml(0, true);
                let has_declaration = tree
                    .rec(0)
                    .children
                    .first()
                    .is_some_and(|first| tree.rec(*first).kind == Kind::Declaration);
                if !has_declaration {
                    rendered.insert_str(
                        0,
                        &format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>{}", new_line()),
                    );
                }
                rendered
            };
            write_file(cx, &target, text.as_bytes(), false)?;
            Ok(Some(Value::AutomationNull))
        }
        ("normalize", 0) => Ok(Some(Value::AutomationNull)),
        _ => Ok(None),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
