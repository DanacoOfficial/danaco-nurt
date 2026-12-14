// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::iis::xml
// Responsibility:   A scanner of XML text with positions and edits that keep the rest of the text as it is.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A scanner of XML text with positions and edits that keep the rest of the
//! text as it is.
//!
//! `applicationHost.config` is edited by people and by tools, so a change must
//! not reformat it: the comments, the order of the attributes and the
//! indentation stay. [`Doc`] scans the text into a flat list of elements with
//! the byte positions of their tags and attributes; every edit returns the new
//! text, made by inserting or cutting text at those positions, and the caller
//! scans the new text again before the next edit.

use nurt_contracts::error::{Error, ErrorCode, Result};

/// An attribute of an element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Attr {
    /// Name of the attribute.
    pub(crate) name: String,
    /// Value with the entities decoded.
    pub(crate) value: String,
    /// Byte range of the text between the quotes.
    pub(crate) value_span: (usize, usize),
}

/// An element with the positions of its tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Element {
    /// Name of the element.
    pub(crate) name: String,
    /// Attributes in the order of the text.
    pub(crate) attrs: Vec<Attr>,
    /// Position of the `<` of the start tag.
    pub(crate) start: usize,
    /// Position after the `>` of the start tag.
    pub(crate) open_end: usize,
    /// Position of the `<` of the end tag; for an empty element tag the
    /// position after it.
    pub(crate) close_start: usize,
    /// Position after the element.
    pub(crate) end: usize,
    /// The element is written as `<name/>`.
    pub(crate) self_closing: bool,
    /// Index of the parent element.
    pub(crate) parent: Option<usize>,
    /// Indexes of the child elements in the order of the text.
    pub(crate) children: Vec<usize>,
}

/// The element that stands for an index that no element has.
static NO_ELEMENT: Element = Element {
    name: String::new(),
    attrs: Vec::new(),
    start: 0,
    open_end: 0,
    close_start: 0,
    end: 0,
    self_closing: false,
    parent: None,
    children: Vec::new(),
};

/// A scanned text.
#[derive(Debug, Clone)]
pub(crate) struct Doc {
    text: String,
    elements: Vec<Element>,
}

/// The line number of the position `at`, from 1.
fn line_of(text: &str, at: usize) -> usize {
    text[..at.min(text.len())].matches('\n').count() + 1
}

/// Builds the error of malformed text at the position.
fn malformed(text: &str, at: usize, what: &str) -> Error {
    Error::new(
        ErrorCode::InvalidValue,
        format!(
            "the configuration is not well-formed XML: {what} at line {}",
            line_of(text, at)
        ),
    )
}

/// Decodes the predefined entities and the numeric references.
pub(crate) fn decode(value: &str) -> String {
    if !value.contains('&') {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(semi) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let entity = &tail[1..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            other => other
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    other
                        .strip_prefix('#')
                        .and_then(|dec| dec.parse::<u32>().ok())
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => out.push(c),
            None => out.push_str(&tail[..=semi]),
        }
        rest = &tail[semi + 1..];
    }
    out.push_str(rest);
    out
}

/// Encodes a value for an attribute written in double quotes.
pub(crate) fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

/// A start tag as scanned.
struct StartTag {
    name: String,
    attrs: Vec<Attr>,
    end: usize,
    self_closing: bool,
}

/// Returns the position after the blank bytes.
fn skip_blank(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}

/// Scans the start tag at the position.
fn scan_start_tag(text: &str, start: usize) -> Result<StartTag> {
    let bytes = text.as_bytes();
    let mut at = start + 1;
    let name_start = at;
    while bytes
        .get(at)
        .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'>' && *byte != b'/')
    {
        at += 1;
    }
    if at == name_start {
        return Err(malformed(text, start, "a tag has no name"));
    }
    let name = text[name_start..at].to_owned();
    let mut attrs = Vec::new();
    loop {
        at = skip_blank(bytes, at);
        match bytes.get(at) {
            None => return Err(malformed(text, start, "a tag is not closed")),
            Some(b'>') => {
                return Ok(StartTag {
                    name,
                    attrs,
                    end: at + 1,
                    self_closing: false,
                });
            }
            Some(b'/') => {
                if bytes.get(at + 1) == Some(&b'>') {
                    return Ok(StartTag {
                        name,
                        attrs,
                        end: at + 2,
                        self_closing: true,
                    });
                }
                return Err(malformed(text, at, "a `/` inside a tag"));
            }
            Some(_) => {
                let attr_start = at;
                while bytes.get(at).is_some_and(|byte| {
                    !byte.is_ascii_whitespace() && !matches!(*byte, b'=' | b'>' | b'/')
                }) {
                    at += 1;
                }
                let attr_name = text[attr_start..at].to_owned();
                at = skip_blank(bytes, at);
                if bytes.get(at) != Some(&b'=') {
                    return Err(malformed(text, at, "an attribute has no value"));
                }
                at = skip_blank(bytes, at + 1);
                let quote = match bytes.get(at) {
                    Some(&q) if q == b'"' || q == b'\'' => q,
                    _ => return Err(malformed(text, at, "a value is not quoted")),
                };
                let value_start = at + 1;
                let mut value_end = value_start;
                while bytes.get(value_end).is_some_and(|byte| *byte != quote) {
                    value_end += 1;
                }
                if value_end >= bytes.len() {
                    return Err(malformed(text, at, "a value is not closed"));
                }
                attrs.push(Attr {
                    name: attr_name,
                    value: decode(&text[value_start..value_end]),
                    value_span: (value_start, value_end),
                });
                at = value_end + 1;
            }
        }
    }
}

/// Position after the first `needle` at or after `from`.
fn after(text: &str, from: usize, needle: &str, what: &str) -> Result<usize> {
    text[from..]
        .find(needle)
        .map(|found| from + found + needle.len())
        .ok_or_else(|| malformed(text, from, what))
}

impl Doc {
    /// Scans `text`.
    ///
    /// # Errors
    ///
    /// `E_INVALID_VALUE` with the line when the text is not well-formed: an
    /// unclosed tag, comment or element, or an end tag that does not match.
    pub(crate) fn parse(text: &str) -> Result<Self> {
        let bytes = text.as_bytes();
        let mut elements: Vec<Element> = Vec::new();
        let mut stack: Vec<usize> = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            if bytes.get(at) != Some(&b'<') {
                at += 1;
                continue;
            }
            let rest = &text[at..];
            if rest.starts_with("<!--") {
                at = after(text, at, "-->", "a comment is not closed")?;
            } else if rest.starts_with("<![CDATA[") {
                at = after(text, at, "]]>", "a CDATA section is not closed")?;
            } else if rest.starts_with("<?") {
                at = after(text, at, "?>", "an instruction is not closed")?;
            } else if rest.starts_with("<!") {
                at = after(text, at, ">", "a declaration is not closed")?;
            } else if rest.starts_with("</") {
                let end = after(text, at, ">", "an end tag is not closed")?;
                let name = text[at + 2..end - 1].trim();
                let Some(top) = stack.pop() else {
                    return Err(malformed(text, at, "an end tag has no start tag"));
                };
                let Some(open) = elements.get_mut(top) else {
                    return Err(malformed(text, at, "an end tag has no start tag"));
                };
                if open.name != name {
                    return Err(malformed(
                        text,
                        at,
                        &format!("`</{name}>` closes `<{}>`", open.name),
                    ));
                }
                open.close_start = at;
                open.end = end;
                at = end;
            } else {
                let tag = scan_start_tag(text, at)?;
                let index = elements.len();
                let parent = stack.last().copied();
                elements.push(Element {
                    name: tag.name,
                    attrs: tag.attrs,
                    start: at,
                    open_end: tag.end,
                    close_start: tag.end,
                    end: tag.end,
                    self_closing: tag.self_closing,
                    parent,
                    children: Vec::new(),
                });
                if let Some(parent_element) = parent.and_then(|parent| elements.get_mut(parent)) {
                    parent_element.children.push(index);
                }
                if !tag.self_closing {
                    stack.push(index);
                }
                at = tag.end;
            }
        }
        if let Some(open) = stack.last().and_then(|open| elements.get(*open)) {
            return Err(malformed(
                text,
                open.start,
                &format!("`<{}>` is not closed", open.name),
            ));
        }
        Ok(Self {
            text: text.to_owned(),
            elements,
        })
    }

    /// The scanned text.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    /// Returns the text of the document.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// The element at `index`.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    /// Returns the element with the index.
    pub(crate) fn element(&self, index: usize) -> &Element {
        self.node(index)
    }

    /// The element at `index`, or an empty element for an index that no
    /// element has.
    fn node(&self, index: usize) -> &Element {
        self.elements.get(index).unwrap_or(&NO_ELEMENT)
    }

    /// The root element.
    pub(crate) fn root(&self) -> Option<usize> {
        self.elements
            .iter()
            .position(|element| element.parent.is_none())
    }

    /// The first child of `index` with `name`.
    pub(crate) fn child(&self, index: usize, name: &str) -> Option<usize> {
        self.node(index)
            .children
            .iter()
            .copied()
            .find(|child| self.node(*child).name == name)
    }

    /// The children of `index` with `name`, in the order of the text.
    pub(crate) fn children(&self, index: usize, name: &str) -> Vec<usize> {
        self.node(index)
            .children
            .iter()
            .copied()
            .filter(|child| self.node(*child).name == name)
            .collect()
    }

    /// The element at the path of names from the root, the first name being
    /// the name of the root.
    pub(crate) fn path(&self, names: &[&str]) -> Option<usize> {
        let (first, rest) = names.split_first()?;
        let mut current = self.root()?;
        if self.node(current).name != *first {
            return None;
        }
        for name in rest {
            current = self.child(current, name)?;
        }
        Some(current)
    }

    /// The value of an attribute.
    pub(crate) fn attr(&self, index: usize, name: &str) -> Option<&str> {
        self.node(index)
            .attrs
            .iter()
            .find(|attr| attr.name == name)
            .map(|attr| attr.value.as_str())
    }

    /// Returns the line ending of the document.
    fn eol(&self) -> &'static str {
        if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }

    /// Returns the start of the line that contains the position.
    fn line_start(&self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |found| found + 1)
    }

    /// The blank text before `at` on its line, when nothing else is there.
    fn lone_indent(&self, at: usize) -> Option<&str> {
        let line = &self.text[self.line_start(at)..at];
        line.chars().all(|c| c == ' ' || c == '\t').then_some(line)
    }

    /// The indentation of the line of the element, or of the parent when the
    /// element does not start its line.
    fn indent_of(&self, index: usize) -> String {
        let mut current = Some(index);
        while let Some(at) = current {
            if let Some(indent) = self.lone_indent(self.node(at).start) {
                return indent.to_owned();
            }
            current = self.node(at).parent;
        }
        String::new()
    }

    /// Returns the text with the range replaced.
    fn splice(&self, from: usize, to: usize, with: &str) -> String {
        let mut out = String::with_capacity(self.text.len() + with.len());
        out.push_str(&self.text[..from]);
        out.push_str(with);
        out.push_str(&self.text[to..]);
        out
    }

    /// Joins the lines with the indent and the line ending of the document.
    fn joined(&self, lines: &[String], indent: &str) -> String {
        let eol = self.eol();
        lines
            .iter()
            .map(|line| format!("{indent}{line}"))
            .collect::<Vec<_>>()
            .join(eol)
    }

    /// The text with `lines` added as the last children of `index`. A line
    /// holds its own indentation relative to the child level.
    pub(crate) fn append_child(&self, index: usize, lines: &[String]) -> String {
        let element = self.node(index);
        let base = self.indent_of(index);
        let eol = self.eol();
        let child_indent = element
            .children
            .last()
            .and_then(|last| self.lone_indent(self.node(*last).start))
            .map_or_else(|| format!("{base}    "), str::to_owned);
        if element.self_closing {
            let tag = &self.text[element.start..element.end];
            let open = format!("{}>", tag.trim_end_matches("/>").trim_end());
            let block = format!(
                "{open}{eol}{}{eol}{base}</{}>",
                self.joined(lines, &child_indent),
                element.name
            );
            return self.splice(element.start, element.end, &block);
        }
        if let Some(close_indent) = self.lone_indent(element.close_start) {
            let line_start = element.close_start - close_indent.len();
            let block = format!("{}{eol}", self.joined(lines, &child_indent));
            return self.splice(line_start, line_start, &block);
        }
        let block = lines
            .iter()
            .map(|line| line.trim_start().to_owned())
            .collect::<Vec<_>>()
            .join("");
        self.splice(element.close_start, element.close_start, &block)
    }

    /// The text with `lines` added after the element at `index`, at its level.
    pub(crate) fn insert_after(&self, index: usize, lines: &[String]) -> String {
        let element = self.node(index);
        let indent = self.indent_of(index);
        let block = format!("{}{}", self.eol(), self.joined(lines, &indent));
        self.splice(element.end, element.end, &block)
    }

    /// The text with `lines` added before the element at `index`, at its level.
    pub(crate) fn insert_before(&self, index: usize, lines: &[String]) -> String {
        let element = self.node(index);
        let indent = self.indent_of(index);
        let eol = self.eol();
        let joined = self.joined(lines, &indent);
        let first = joined
            .strip_prefix(indent.as_str())
            .unwrap_or(&joined)
            .to_owned();
        let block = format!("{first}{eol}{indent}");
        self.splice(element.start, element.start, &block)
    }

    /// The text without the element at `index`, with its line when the
    /// element is alone on it.
    pub(crate) fn remove(&self, index: usize) -> String {
        let element = self.node(index);
        let (mut from, mut to) = (element.start, element.end);
        if let Some(indent) = self.lone_indent(element.start) {
            let tail = &self.text[element.end..];
            let blank = tail.len() - tail.trim_start_matches([' ', '\t']).len();
            let after_blank = &tail[blank..];
            let line_end = if after_blank.starts_with("\r\n") {
                Some(2)
            } else if after_blank.starts_with('\n') {
                Some(1)
            } else if after_blank.is_empty() {
                Some(0)
            } else {
                None
            };
            if let Some(newline) = line_end {
                from = element.start - indent.len();
                to = element.end + blank + newline;
            }
        }
        self.splice(from, to, "")
    }

    /// The text with the attribute set: replaced when the element has it and
    /// added at the end of the start tag otherwise.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    /// Returns the text with the attribute of the element set.
    pub(crate) fn set_attr(&self, index: usize, name: &str, value: &str) -> String {
        let element = self.node(index);
        let encoded = encode(value);
        if let Some(attr) = element.attrs.iter().find(|attr| attr.name == name) {
            return self.splice(attr.value_span.0, attr.value_span.1, &encoded);
        }
        let mut at = if element.self_closing {
            element.open_end - 2
        } else {
            element.open_end - 1
        };
        while at > element.start
            && self.text.as_bytes().get(at - 1) == Some(&b' ')
            && element.self_closing
        {
            at -= 1;
        }
        self.splice(at, at, &format!(" {name}=\"{encoded}\""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "<?xml version=\"1.0\"?>\n<!-- note -->\n<configuration>\n    <sites>\n        <site name=\"A &amp; B\" id=\"1\">\n            <bindings />\n        </site>\n        <siteDefaults />\n    </sites>\n</configuration>\n";

    /// Covers the case: scans elements attributes and positions.
    #[test]
    fn scans_elements_attributes_and_positions() {
        let doc = Doc::parse(SAMPLE).unwrap();
        let sites = doc.path(&["configuration", "sites"]).unwrap();
        let site = doc.child(sites, "site").unwrap();
        assert_eq!(doc.attr(site, "name"), Some("A & B"));
        assert_eq!(doc.attr(site, "id"), Some("1"));
        assert_eq!(doc.children(sites, "site").len(), 1);
        assert!(
            doc.element(doc.child(site, "bindings").unwrap())
                .self_closing
        );
        let element = doc.element(site);
        assert_eq!(&SAMPLE[element.start..element.start + 5], "<site");
        assert!(SAMPLE[element.close_start..element.end].starts_with("</site>"));
    }

    /// Covers the case: rejects text that is not well formed.
    #[test]
    fn rejects_text_that_is_not_well_formed() {
        for bad in ["<a><b></a>", "<a>", "<a b=c/>", "<a><!-- x</a>", "</a>"] {
            assert_eq!(
                Doc::parse(bad).unwrap_err().code(),
                ErrorCode::InvalidValue,
                "{bad}"
            );
        }
    }

    /// Covers the case: decodes and encodes entities.
    #[test]
    fn decodes_and_encodes_entities() {
        assert_eq!(decode("a&amp;b&lt;&#65;&#x42;&bogus;"), "a&b<AB&bogus;");
        assert_eq!(encode("a&b<\"c\">"), "a&amp;b&lt;&quot;c&quot;&gt;");
    }

    /// Covers the case: appends a child at the level of the others.
    #[test]
    fn appends_a_child_at_the_level_of_the_others() {
        let doc = Doc::parse(SAMPLE).unwrap();
        let sites = doc.path(&["configuration", "sites"]).unwrap();
        let out = doc.append_child(sites, &["<added />".to_owned()]);
        assert!(out.contains("        <siteDefaults />\n        <added />\n    </sites>"));
        assert!(Doc::parse(&out).is_ok());
    }

    /// Covers the case: appends a child to an empty element tag.
    #[test]
    fn appends_a_child_to_an_empty_element_tag() {
        let doc = Doc::parse(SAMPLE).unwrap();
        let site = doc
            .child(doc.path(&["configuration", "sites"]).unwrap(), "site")
            .unwrap();
        let bindings = doc.child(site, "bindings").unwrap();
        let out = doc.append_child(
            bindings,
            &[
                "<binding p=\"1\" />".to_owned(),
                "<binding p=\"2\" />".to_owned(),
            ],
        );
        assert!(out.contains(
            "<bindings>\n                <binding p=\"1\" />\n                <binding p=\"2\" />\n            </bindings>"
        ));
        assert!(Doc::parse(&out).is_ok());
    }

    /// Covers the case: inserts before and after an element.
    #[test]
    fn inserts_before_and_after_an_element() {
        let doc = Doc::parse(SAMPLE).unwrap();
        let sites = doc.path(&["configuration", "sites"]).unwrap();
        let defaults = doc.child(sites, "siteDefaults").unwrap();
        let before = doc.insert_before(defaults, &["<one />".to_owned(), "    <two />".to_owned()]);
        assert!(before.contains("        <one />\n            <two />\n        <siteDefaults />"));
        let site = doc.child(sites, "site").unwrap();
        let after = doc.insert_after(site, &["<next />".to_owned()]);
        assert!(after.contains("</site>\n        <next />\n        <siteDefaults />"));
        assert!(Doc::parse(&before).is_ok() && Doc::parse(&after).is_ok());
    }

    /// Covers the case: removes an element with its line.
    #[test]
    fn removes_an_element_with_its_line() {
        let doc = Doc::parse(SAMPLE).unwrap();
        let sites = doc.path(&["configuration", "sites"]).unwrap();
        let out = doc.remove(doc.child(sites, "site").unwrap());
        assert_eq!(
            out,
            "<?xml version=\"1.0\"?>\n<!-- note -->\n<configuration>\n    <sites>\n        <siteDefaults />\n    </sites>\n</configuration>\n"
        );
    }

    /// Covers the case: sets and adds attributes and keeps the rest.
    #[test]
    fn sets_and_adds_attributes_and_keeps_the_rest() {
        let doc = Doc::parse(SAMPLE).unwrap();
        let sites = doc.path(&["configuration", "sites"]).unwrap();
        let site = doc.child(sites, "site").unwrap();
        let replaced = doc.set_attr(site, "id", "7");
        assert!(replaced.contains("id=\"7\""));
        assert!(replaced.contains("<!-- note -->"));
        let defaults = doc.child(sites, "siteDefaults").unwrap();
        let added = doc.set_attr(defaults, "x", "a\"b");
        assert!(added.contains("<siteDefaults x=\"a&quot;b\" />"));
        let extra = doc.set_attr(site, "extra", "1");
        assert!(extra.contains("id=\"1\" extra=\"1\">"));
        assert!(Doc::parse(&added).is_ok() && Doc::parse(&extra).is_ok());
    }

    /// Covers the case: keeps the line ends of the text.
    #[test]
    fn keeps_the_line_ends_of_the_text() {
        let text = SAMPLE.replace('\n', "\r\n");
        let doc = Doc::parse(&text).unwrap();
        let sites = doc.path(&["configuration", "sites"]).unwrap();
        let out = doc.append_child(sites, &["<added />".to_owned()]);
        assert!(out.contains("<added />\r\n    </sites>"));
        assert!(!out.replace("\r\n", "").contains('\n'));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
