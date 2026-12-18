// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::dsc::mof
// Responsibility:   Writing and reading the MOF documents of a configuration.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The MOF document of a node: a comment with the target node, one instance
//! per resource and the document instance.

use super::{DEFAULT_NODE, MODULE_NAME, MODULE_VERSION, MofValue, Resource, class_of};

/// The text of a string literal: quoted, with the escapes MOF knows.
fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        match character {
            '\\' => quoted.push_str("\\\\"),
            '"' => quoted.push_str("\\\""),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// A property value as MOF writes it.
fn render(value: &MofValue) -> String {
    match value {
        MofValue::Text(text) => quote(text),
        MofValue::Number(text) => text.clone(),
        MofValue::Bool(_) => value.text(),
        MofValue::List(items) => {
            let rendered: Vec<String> = items.iter().map(render).collect();
            format!("{{{}}}", rendered.join(","))
        }
    }
}

/// The document of `node` for the resources, made by `configuration`.
pub(crate) fn write(configuration: &str, node: &str, resources: &[&Resource]) -> String {
    let mut out = format!("/*\n@TargetNode='{node}'\n*/\n");
    for (index, resource) in resources.iter().enumerate() {
        let class = class_of(&resource.kind).unwrap_or("OMI_BaseResource");
        out.push_str(&format!(
            "\ninstance of {class} as ${class}{}ref\n{{\nResourceID = {};\n",
            index + 1,
            quote(&resource.id())
        ));
        for (key, value) in &resource.props {
            out.push_str(&format!(" {key} = {};\n", render(value)));
        }
        out.push_str(&format!(
            " ModuleName = {};\n ModuleVersion = {};\n ConfigurationName = {};\n}};\n",
            quote(MODULE_NAME),
            quote(MODULE_VERSION),
            quote(configuration)
        ));
    }
    out.push_str(&format!(
        "\ninstance of OMI_ConfigurationDocument\n{{\n Version = \"2.0.0\";\n MinimumCompatibleVersion = \"1.0.0\";\n Name = {};\n}};\n",
        quote(configuration)
    ));
    out
}

/// The node a document is for: the `@TargetNode` of its header comment.
pub(crate) fn target_node(text: &str) -> String {
    text.find("@TargetNode='")
        .and_then(|start| {
            let rest = &text[start + "@TargetNode='".len()..];
            rest.find('\'').map(|end| rest[..end].to_owned())
        })
        .unwrap_or_else(|| DEFAULT_NODE.to_owned())
}

/// A cursor over the characters of a document.
struct Reader {
    chars: Vec<char>,
    at: usize,
}

impl Reader {
    /// The character under the cursor.
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    /// Whether the text at the cursor starts with `prefix`.
    fn starts(&self, prefix: &str) -> bool {
        prefix
            .chars()
            .enumerate()
            .all(|(offset, c)| self.chars.get(self.at + offset) == Some(&c))
    }

    /// Skips white space and comments.
    fn skip(&mut self) {
        loop {
            while self.peek().is_some_and(char::is_whitespace) {
                self.at += 1;
            }
            if self.starts("/*") {
                while self.peek().is_some() && !self.starts("*/") {
                    self.at += 1;
                }
                self.at = (self.at + 2).min(self.chars.len());
            } else if self.starts("//") {
                while self.peek().is_some_and(|c| c != '\n') {
                    self.at += 1;
                }
            } else {
                return;
            }
        }
    }

    /// A word: letters, digits and the characters of names and numbers.
    fn word(&mut self) -> String {
        let start = self.at;
        while self
            .peek()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '$' | '.' | '-' | ':'))
        {
            self.at += 1;
        }
        self.chars
            .get(start..self.at)
            .unwrap_or_default()
            .iter()
            .collect()
    }

    /// Consumes `expected` or reports what was found.
    fn expect(&mut self, expected: char) -> Result<(), String> {
        if self.peek() == Some(expected) {
            self.at += 1;
            Ok(())
        } else {
            Err(format!("Expected '{expected}' at position {}.", self.at))
        }
    }

    /// A string literal; the cursor is on the opening quote.
    fn string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut text = String::new();
        while let Some(c) = self.peek() {
            self.at += 1;
            match c {
                '"' => return Ok(text),
                '\\' => {
                    let escaped = self.peek().unwrap_or('\\');
                    self.at += 1;
                    text.push(match escaped {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        other => other,
                    });
                }
                other => text.push(other),
            }
        }
        Err("A string is not closed.".to_owned())
    }

    /// An array; the cursor is on the opening brace.
    fn list(&mut self) -> Result<MofValue, String> {
        self.expect('{')?;
        let mut items = Vec::new();
        loop {
            self.skip();
            if self.peek() == Some('}') {
                self.at += 1;
                return Ok(MofValue::List(items));
            }
            items.push(self.value()?);
            self.skip();
            if self.peek() == Some(',') {
                self.at += 1;
            }
        }
    }

    /// A value: a string, an array, `True`, `False` or a number.
    fn value(&mut self) -> Result<MofValue, String> {
        match self.peek() {
            Some('"') => self.string().map(MofValue::Text),
            Some('{') => self.list(),
            _ => {
                let word = self.word();
                match word.to_ascii_lowercase().as_str() {
                    "true" => Ok(MofValue::Bool(true)),
                    "false" => Ok(MofValue::Bool(false)),
                    "" => Err(format!("A value is missing at position {}.", self.at)),
                    _ => Ok(MofValue::Number(word)),
                }
            }
        }
    }

    /// The properties of an instance, up to and including `};`.
    fn properties(&mut self) -> Result<Vec<(String, MofValue)>, String> {
        self.expect('{')?;
        let mut props = Vec::new();
        loop {
            self.skip();
            if self.peek() == Some('}') {
                self.at += 1;
                self.skip();
                return self.expect(';').map(|()| props);
            }
            let key = self.word();
            self.skip();
            self.expect('=')?;
            self.skip();
            let value = self.value()?;
            self.skip();
            self.expect(';')?;
            props.push((key, value));
        }
    }
}

/// The resources of a document; instances of other classes are skipped.
pub(crate) fn parse(text: &str) -> Result<Vec<Resource>, String> {
    let mut reader = Reader {
        chars: text.chars().collect(),
        at: 0,
    };
    let mut resources = Vec::new();
    loop {
        reader.skip();
        if reader.peek().is_none() {
            return Ok(resources);
        }
        if reader.word() != "instance" {
            return Err(format!(
                "An instance is expected at position {}.",
                reader.at
            ));
        }
        reader.skip();
        reader.word();
        reader.skip();
        let class = reader.word();
        reader.skip();
        if reader.starts("as ") {
            reader.word();
            reader.skip();
            reader.word();
            reader.skip();
        }
        let props = reader.properties()?;
        if let Some(resource) = resource_of(&class, props) {
            resources.push(resource);
        }
    }
}

/// The resource an instance describes, without the properties the document
/// adds; `None` for an instance of another class.
fn resource_of(class: &str, props: Vec<(String, MofValue)>) -> Option<Resource> {
    let id = props
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("ResourceID"))
        .map(|(_, value)| value.text())?;
    let (kind, name) = id.strip_prefix('[')?.split_once(']')?;
    let known = super::RESOURCES.iter().any(|(_, c)| *c == class);
    known.then(|| Resource {
        kind: kind.to_owned(),
        name: name.to_owned(),
        props: props
            .into_iter()
            .filter(|(key, _)| {
                ![
                    "ResourceID",
                    "ModuleName",
                    "ModuleVersion",
                    "ConfigurationName",
                ]
                .iter()
                .any(|skipped| key.eq_ignore_ascii_case(skipped))
            })
            .collect(),
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
