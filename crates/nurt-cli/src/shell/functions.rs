// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::functions
// Responsibility:   Functions defined in the startup files and made available to every line of the session.
// Dependencies:     scan
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Functions defined in the startup files.
//!
//! Every line of a session is a program of its own, and a program sees the
//! functions it defines itself. The functions of the startup files are kept
//! as text; a line that calls one of them runs with the definitions placed
//! before it, so `define greet(name: text) { … }` in `init.nurt` makes
//! `greet("ann")` work at the prompt.

use super::scan::CodeChars;

/// The functions of a session, by name, in the order they were defined.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Functions {
    definitions: Vec<(String, String)>,
}

/// Reads the name of the function that `text` defines: the identifier after
/// `define`.
fn defined_name(text: &str) -> Option<&str> {
    let rest = text.trim_start().strip_prefix("define")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let end = rest
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .unwrap_or(rest.len());
    let name = &rest[..end];
    (!name.is_empty() && rest[end..].trim_start().starts_with('(')).then_some(name)
}

/// The line with every character outside code (text and comments) replaced by
/// a space.
fn code_only(line: &str) -> String {
    CodeChars::new(line)
        .map(|(_, ch, code)| if code { ch } else { ' ' })
        .collect()
}

/// Returns whether the code calls the function.
fn calls(code: &str, name: &str) -> bool {
    let call = format!("{name}(");
    code.match_indices(&call).any(|(index, _)| {
        code[..index].chars().next_back().is_none_or(|before| {
            !(before.is_ascii_alphanumeric() || before == '_' || before == '.')
        })
    })
}

impl Functions {
    /// Creates an empty set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the definition `text`, replacing an earlier definition of the same
    /// name. Returns the name of the function.
    ///
    /// # Errors
    ///
    /// Returns the reason when `text` is not a definition `define name(…) { … }`.
    pub fn define(&mut self, text: &str) -> Result<String, String> {
        let name = defined_name(text)
            .ok_or_else(|| "a function is defined as `define name(parameters) { … }`".to_owned())?
            .to_owned();
        self.definitions.retain(|(known, _)| *known != name);
        self.definitions
            .push((name.clone(), text.trim().to_owned()));
        Ok(name)
    }

    /// Whether a function `name` is defined.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.definitions.iter().any(|(known, _)| known == name)
    }

    /// The definitions of the functions, in the order they were made.
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.definitions.iter().map(|(_, text)| text.as_str())
    }

    /// Names of the functions.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.definitions.iter().map(|(name, _)| name.as_str())
    }

    /// Whether no function is defined.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.definitions.is_empty()
    }

    /// Names of the parameters of the function `name`, in order.
    #[must_use]
    pub fn parameters(&self, name: &str) -> Vec<String> {
        let Some((_, text)) = self.definitions.iter().find(|(known, _)| known == name) else {
            return Vec::new();
        };
        let Some((_, after)) = text.split_once('(') else {
            return Vec::new();
        };
        let header = after.split_once(')').map_or(after, |(header, _)| header);
        header
            .split(',')
            .filter_map(|parameter| {
                let name = parameter.split(':').next()?.trim();
                (!name.is_empty()).then(|| name.to_owned())
            })
            .collect()
    }

    /// The text of the program for `line`: the definitions followed by the
    /// line when the line calls a function of the session, and the line itself
    /// otherwise.
    #[must_use]
    pub fn program(&self, line: &str) -> String {
        if self.definitions.is_empty() {
            return line.to_owned();
        }
        let code = code_only(line);
        if !self.definitions.iter().any(|(name, _)| calls(&code, name)) {
            return line.to_owned();
        }
        let mut program = String::new();
        for (_, text) in &self.definitions {
            program.push_str(text);
            program.push('\n');
        }
        program.push_str(line);
        program
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds the functions for the tests.
    fn functions() -> Functions {
        let mut functions = Functions::new();
        functions
            .define("define greet(name: text, loud: bool = false) {\n    list @name\n}")
            .unwrap();
        functions
    }

    /// Covers the case: a definition gives its name and parameters.
    #[test]
    fn a_definition_gives_its_name_and_parameters() {
        let functions = functions();
        assert!(functions.contains("greet"));
        assert_eq!(functions.parameters("greet"), ["name", "loud"]);
        assert_eq!(functions.names().collect::<Vec<_>>(), ["greet"]);
    }

    /// Covers the case: only a definition is accepted.
    #[test]
    fn only_a_definition_is_accepted() {
        let mut functions = Functions::new();
        assert!(functions.define("list \"/a\"").is_err());
        assert!(functions.define("definex() {}").is_err());
        assert!(functions.define("define f {}").is_err());
        assert!(functions.is_empty());
    }

    /// Covers the case: a call brings the definitions.
    #[test]
    fn a_call_brings_the_definitions() {
        let functions = functions();
        let program = functions.program("greet(\"ann\")");
        assert!(program.starts_with("define greet("));
        assert!(program.ends_with("\ngreet(\"ann\")"));
        assert_eq!(functions.program("list \"/a\""), "list \"/a\"");
    }

    /// Covers the case: text and other names are not calls.
    #[test]
    fn text_and_other_names_are_not_calls() {
        let functions = functions();
        assert_eq!(
            functions.program("write \"/a\" text: \"greet(x)\""),
            "write \"/a\" text: \"greet(x)\""
        );
        assert_eq!(functions.program("regreet(1)"), "regreet(1)");
        assert_eq!(functions.program("x.greet(1)"), "x.greet(1)");
    }

    /// Covers the case: a new definition replaces the old one.
    #[test]
    fn a_new_definition_replaces_the_old_one() {
        let mut functions = functions();
        functions.define("define greet() { list \"/b\" }").unwrap();
        assert_eq!(functions.parameters("greet"), Vec::<String>::new());
        assert_eq!(functions.names().count(), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
