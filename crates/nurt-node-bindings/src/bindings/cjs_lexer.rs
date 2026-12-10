// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/cjs_lexer.rs
// Responsibility:   The cjs_lexer binding: detection of the named exports of CommonJS source text.
// Dependencies:     std, nurt_js, crate::environment, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `cjs_lexer` binding.
//!
//! `import { name } from './file.cjs'` needs the names that a CommonJS module
//! exports before the module runs. Node answers with `cjs-module-lexer`, a
//! scanner that recognises the patterns that compilers and hand-written code
//! produce. [`analyze`] is the scanner of this runtime; it recognises:
//!
//! * `exports.name = ...`, `exports['name'] = ...` and the same forms on
//!   `module.exports`;
//! * `Object.defineProperty(exports, 'name', ...)`, including `__esModule`;
//! * `module.exports = { a, b: 1, 'c': 2, d() {}, ...require('x') }`;
//! * `module.exports = require('x')` and `__exportStar(require('x'))` (the
//!   helpers of `tslib` and `TypeScript`, also `__export`);
//! * the re-export loop of Babel, `Object.keys(_x).forEach(...)`, when `_x` was
//!   assigned from `require('x')` (also wrapped in `_interopRequireWildcard` or
//!   `__importStar`).
//!
//! Comments, string literals, template literals and regular expression
//! literals are skipped. The binding exports `parse(source)`, which returns
//! `{ exports, reexports }`: the names and the specifiers whose names the
//! module re-exports.

use std::collections::HashMap;

use nurt_js::{CallInfo, JsResult, Scope, ScopeExt, Value};

use crate::environment::Environment;
use crate::errors;

/// Names that a CommonJS module exports and the modules it re-exports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Analysis {
    /// Names of the exports, in the order of first appearance, with no
    /// duplicates.
    pub exports: Vec<String>,
    /// Specifiers of the modules whose exports this module re-exports, in the
    /// order of first appearance, with no duplicates.
    pub reexports: Vec<String>,
}

/// Words after which a `/` starts a regular expression and not a division.
const REGEX_KEYWORDS: [&str; 14] = [
    "return",
    "typeof",
    "instanceof",
    "in",
    "of",
    "new",
    "delete",
    "void",
    "throw",
    "case",
    "do",
    "else",
    "yield",
    "await",
];

/// Wrappers around `require(...)` that a compiler puts in an import binding.
const IMPORT_WRAPPERS: [&str; 4] = [
    "_interopRequireWildcard",
    "__importStar",
    "_interopRequireDefault",
    "__importDefault",
];

/// Finds the named exports and the re-exports of the CommonJS source `source`.
///
/// The scan never fails: text it does not understand yields fewer names, not an
/// error, because the module still runs and exposes every property through its
/// `default` export.
pub fn analyze(source: &str) -> Analysis {
    let mut lexer = Lexer {
        text: source,
        src: source.as_bytes(),
        pos: 0,
        previous: 0,
        regex_allowed: true,
        bindings: HashMap::new(),
        analysis: Analysis::default(),
    };
    lexer.run();
    lexer.analysis
}

struct Lexer<'a> {
    text: &'a str,
    src: &'a [u8],
    pos: usize,
    /// The last punctuation byte, 0 after any other token.
    previous: u8,
    regex_allowed: bool,
    /// Identifiers that were assigned `require('spec')`, with the specifier.
    bindings: HashMap<String, String>,
    analysis: Analysis,
}

/// Reports whether the byte can start an identifier.
fn is_identifier_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$' || byte >= 0x80
}

/// Reports whether the byte can be a part of an identifier.
fn is_identifier_part(byte: u8) -> bool {
    is_identifier_start(byte) || byte.is_ascii_digit()
}

impl Lexer<'_> {
    /// Returns the byte at `index`, or 0 when the index is out of range.
    fn byte(&self, index: usize) -> u8 {
        self.src.get(index).copied().unwrap_or_default()
    }

    /// Runs the lexer over the source.
    fn run(&mut self) {
        while self.pos < self.src.len() {
            let byte = self.byte(self.pos);
            match byte {
                b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c => self.pos += 1,
                b'/' => self.slash(),
                b'\'' | b'"' => {
                    self.pos = self.skip_string(self.pos);
                    self.token_done(0, false);
                }
                b'`' => {
                    self.pos = self.skip_template(self.pos);
                    self.token_done(0, false);
                }
                _ if is_identifier_start(byte) => self.identifier(),
                _ if byte.is_ascii_digit() => {
                    while self.pos < self.src.len()
                        && (is_identifier_part(self.byte(self.pos)) || self.byte(self.pos) == b'.')
                    {
                        self.pos += 1;
                    }
                    self.token_done(0, false);
                }
                _ => {
                    self.pos += 1;
                    self.token_done(byte, byte != b')' && byte != b']');
                }
            }
        }
    }

    /// Records that a token is done with the previous byte.
    fn token_done(&mut self, previous: u8, regex_allowed: bool) {
        self.previous = previous;
        self.regex_allowed = regex_allowed;
    }

    /// Handles a slash, which starts a comment, a regular expression or a division.
    fn slash(&mut self) {
        match self.src.get(self.pos + 1) {
            Some(b'/') => self.pos = self.skip_line_comment(self.pos),
            Some(b'*') => self.pos = self.skip_block_comment(self.pos),
            _ if self.regex_allowed => {
                self.pos = self.skip_regex(self.pos);
                self.token_done(0, false);
            }
            _ => {
                self.pos += 1;
                self.token_done(b'/', true);
            }
        }
    }

    /// Returns the position after the line comment.
    fn skip_line_comment(&self, start: usize) -> usize {
        let mut pos = start + 2;
        while pos < self.src.len() && self.byte(pos) != b'\n' {
            pos += 1;
        }
        pos
    }

    /// Returns the position after the block comment.
    fn skip_block_comment(&self, start: usize) -> usize {
        let mut pos = start + 2;
        while pos + 1 < self.src.len() {
            if self.byte(pos) == b'*' && self.byte(pos + 1) == b'/' {
                return pos + 2;
            }
            pos += 1;
        }
        self.src.len()
    }

    /// Returns the position after the string.
    fn skip_string(&self, start: usize) -> usize {
        let quote = self.byte(start);
        let mut pos = start + 1;
        while pos < self.src.len() {
            match self.byte(pos) {
                b'\\' => pos += 2,
                byte if byte == quote => return pos + 1,
                b'\n' => return pos,
                _ => pos += 1,
            }
        }
        self.src.len()
    }

    /// Returns the position after the template.
    fn skip_template(&self, start: usize) -> usize {
        let mut pos = start + 1;
        while pos < self.src.len() {
            match self.byte(pos) {
                b'\\' => pos += 2,
                b'`' => return pos + 1,
                b'$' if self.src.get(pos + 1) == Some(&b'{') => {
                    pos = self.skip_balanced(pos + 1);
                }
                _ => pos += 1,
            }
        }
        self.src.len()
    }

    /// Returns the position after the regular expression.
    fn skip_regex(&self, start: usize) -> usize {
        let mut pos = start + 1;
        let mut in_class = false;
        while pos < self.src.len() {
            match self.byte(pos) {
                b'\\' => pos += 2,
                b'[' => {
                    in_class = true;
                    pos += 1;
                }
                b']' => {
                    in_class = false;
                    pos += 1;
                }
                b'/' if !in_class => {
                    pos += 1;
                    while pos < self.src.len() && is_identifier_part(self.byte(pos)) {
                        pos += 1;
                    }
                    return pos;
                }
                b'\n' => return pos,
                _ => pos += 1,
            }
        }
        self.src.len()
    }

    /// Skips the bracket group that opens at `start` (one of `(`, `[`, `{`),
    /// with the strings, comments and nested groups inside, and returns the
    /// position after the closing bracket.
    fn skip_balanced(&self, start: usize) -> usize {
        let mut depth = 0usize;
        let mut pos = start;
        while pos < self.src.len() {
            match self.byte(pos) {
                b'(' | b'[' | b'{' => {
                    depth += 1;
                    pos += 1;
                }
                b')' | b']' | b'}' => {
                    depth = depth.saturating_sub(1);
                    pos += 1;
                    if depth == 0 {
                        return pos;
                    }
                }
                b'\'' | b'"' => pos = self.skip_string(pos),
                b'`' => pos = self.skip_template(pos),
                b'/' if self.src.get(pos + 1) == Some(&b'/') => pos = self.skip_line_comment(pos),
                b'/' if self.src.get(pos + 1) == Some(&b'*') => pos = self.skip_block_comment(pos),
                _ => pos += 1,
            }
        }
        self.src.len()
    }

    /// Skips an expression up to a `,` or a closing bracket at depth zero and
    /// returns the position of that character.
    fn skip_expression(&self, start: usize) -> usize {
        let mut pos = start;
        while pos < self.src.len() {
            match self.byte(pos) {
                b',' | b'}' | b')' | b']' => return pos,
                b'(' | b'[' | b'{' => pos = self.skip_balanced(pos),
                b'\'' | b'"' => pos = self.skip_string(pos),
                b'`' => pos = self.skip_template(pos),
                b'/' if self.src.get(pos + 1) == Some(&b'/') => pos = self.skip_line_comment(pos),
                b'/' if self.src.get(pos + 1) == Some(&b'*') => pos = self.skip_block_comment(pos),
                _ => pos += 1,
            }
        }
        self.src.len()
    }

    /// Returns the position after the white space.
    fn skip_space(&self, start: usize) -> usize {
        let mut pos = start;
        while pos < self.src.len() {
            match self.byte(pos) {
                b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c => pos += 1,
                b'/' if self.src.get(pos + 1) == Some(&b'/') => pos = self.skip_line_comment(pos),
                b'/' if self.src.get(pos + 1) == Some(&b'*') => pos = self.skip_block_comment(pos),
                _ => break,
            }
        }
        pos
    }

    /// Position after the byte `expected` when it follows `start` (after
    /// space), else `None`.
    fn byte_at(&self, start: usize, expected: u8) -> Option<usize> {
        let pos = self.skip_space(start);
        (self.src.get(pos) == Some(&expected)).then_some(pos + 1)
    }

    /// Position after the identifier `word` when it follows `start`.
    fn word_at(&self, start: usize, word: &str) -> Option<usize> {
        let pos = self.skip_space(start);
        let (found, end) = self.identifier_at(pos)?;
        (found == word).then_some(end)
    }

    /// Returns the identifier at the position with its end.
    fn identifier_at(&self, pos: usize) -> Option<(&str, usize)> {
        if !self.src.get(pos).copied().is_some_and(is_identifier_start) {
            return None;
        }
        let mut end = pos + 1;
        while end < self.src.len() && is_identifier_part(self.byte(end)) {
            end += 1;
        }
        Some((&self.text[pos..end], end))
    }

    /// The content of the string literal at `start` (after space) and the
    /// position after it. A literal with an escape is not read.
    fn string_at(&self, start: usize) -> Option<(String, usize)> {
        let pos = self.skip_space(start);
        let quote = *self.src.get(pos)?;
        if quote != b'\'' && quote != b'"' {
            return None;
        }
        let mut end = pos + 1;
        while end < self.src.len() && self.byte(end) != quote {
            if self.byte(end) == b'\\' || self.byte(end) == b'\n' {
                return None;
            }
            end += 1;
        }
        if end >= self.src.len() {
            return None;
        }
        Some((self.text[pos + 1..end].to_owned(), end + 1))
    }

    /// `=` that is not `==` or `=>`; returns the position after it.
    fn assignment_at(&self, start: usize) -> Option<usize> {
        let pos = self.byte_at(start, b'=')?;
        match self.src.get(pos) {
            Some(b'=') | Some(b'>') => None,
            _ => Some(pos),
        }
    }

    /// Adds the name to the exports.
    fn add_export(&mut self, name: &str) {
        if !self.analysis.exports.iter().any(|known| known == name) {
            self.analysis.exports.push(name.to_owned());
        }
    }

    /// Adds the specifier to the re-exports.
    fn add_reexport(&mut self, specifier: String) {
        if !self.analysis.reexports.contains(&specifier) {
            self.analysis.reexports.push(specifier);
        }
    }

    /// Handles an identifier.
    fn identifier(&mut self) {
        let start = self.pos;
        let mut end = start + 1;
        while end < self.src.len() && is_identifier_part(self.byte(end)) {
            end += 1;
        }
        self.pos = end;
        let text = self.text;
        let word = &text[start..end];
        let member = self.previous == b'.';
        if !member || word.starts_with("__export") {
            self.dispatch(word, end);
        }
        self.token_done(0, REGEX_KEYWORDS.contains(&word));
    }

    /// Dispatches on the word.
    fn dispatch(&mut self, word: &str, end: usize) {
        match word {
            "exports" => self.exports_member(end),
            "module" => {
                if let Some(after) = self.byte_at(end, b'.')
                    && let Some(after) = self.word_at(after, "exports") {
                        self.module_exports(after);
                    }
            }
            "Object" => self.object_call(end),
            "__exportStar" | "__export" => self.export_star(end),
            _ => self.binding(word, end),
        }
    }

    /// `exports.name =` and `exports['name'] =`.
    fn exports_member(&mut self, end: usize) {
        if let Some(after) = self.byte_at(end, b'.') {
            let pos = self.skip_space(after);
            if let Some((name, next)) = self.identifier_at(pos)
                && self.assignment_at(next).is_some() {
                    let name = name.to_owned();
                    self.add_export(&name);
                }
        } else if let Some(after) = self.byte_at(end, b'[')
            && let Some((name, next)) = self.string_at(after)
                && let Some(close) = self.byte_at(next, b']')
                    && self.assignment_at(close).is_some() {
                        self.add_export(&name);
                    }
    }

    /// What follows `module.exports`.
    fn module_exports(&mut self, end: usize) {
        if let Some(after) = self.assignment_at(end) {
            self.module_exports_value(after);
            return;
        }
        self.exports_member(end);
    }

    /// Handles the value assigned to module.exports.
    fn module_exports_value(&mut self, start: usize) {
        if let Some((specifier, _)) = self.require_call(start) {
            self.add_reexport(specifier);
            return;
        }
        if let Some(after) = self.byte_at(start, b'{') {
            self.object_literal(after);
        }
    }

    /// `require('x')`; returns the specifier and the position after the call.
    fn require_call(&self, start: usize) -> Option<(String, usize)> {
        let after_word = self.word_at(start, "require")?;
        let after_paren = self.byte_at(after_word, b'(')?;
        let (specifier, next) = self.string_at(after_paren)?;
        let close = self.byte_at(next, b')')?;
        Some((specifier, close))
    }

    /// The body of `module.exports = { ... }`, starting after the brace.
    fn object_literal(&mut self, start: usize) {
        let mut pos = start;
        loop {
            pos = self.skip_space(pos);
            match self.src.get(pos) {
                None | Some(b'}') => return,
                Some(b',') => pos += 1,
                Some(b'.') => {
                    if !self.src.get(pos..).unwrap_or_default().starts_with(b"...") {
                        return;
                    }
                    if let Some((specifier, next)) = self.require_call(pos + 3) {
                        self.add_reexport(specifier);
                        pos = next;
                    } else {
                        pos = self.skip_expression(pos + 3);
                    }
                }
                Some(_) => {
                    let key = match self.identifier_at(pos) {
                        Some((name, next)) => Some((name.to_owned(), next)),
                        None => self.string_at(pos),
                    };
                    let Some((name, next)) = key else {
                        return;
                    };
                    let after = self.skip_space(next);
                    match self.src.get(after) {
                        Some(b':') => {
                            self.add_export(&name);
                            pos = self.skip_expression(after + 1);
                        }
                        Some(b'(') => {
                            self.add_export(&name);
                            let params_end = self.skip_balanced(after);
                            let body = self.skip_space(params_end);
                            if self.src.get(body) != Some(&b'{') {
                                return;
                            }
                            pos = self.skip_balanced(body);
                        }
                        Some(b',') | Some(b'}') => {
                            self.add_export(&name);
                            pos = after;
                        }
                        _ => return,
                    }
                }
            }
        }
    }

    /// `Object.defineProperty(exports, 'name', ...)` and
    /// `Object.keys(binding).forEach(`.
    fn object_call(&mut self, end: usize) {
        let Some(after_dot) = self.byte_at(end, b'.') else {
            return;
        };
        if let Some(after) = self.word_at(after_dot, "defineProperty") {
            let Some(open) = self.byte_at(after, b'(') else {
                return;
            };
            let target = if let Some(next) = self.word_at(open, "exports") {
                Some(next)
            } else if let Some(next) = self.word_at(open, "module") {
                self.byte_at(next, b'.')
                    .and_then(|dot| self.word_at(dot, "exports"))
            } else {
                None
            };
            let Some(target) = target else {
                return;
            };
            let Some(comma) = self.byte_at(target, b',') else {
                return;
            };
            if let Some((name, _)) = self.string_at(comma) {
                self.add_export(&name);
            }
        } else if let Some(after) = self.word_at(after_dot, "keys") {
            let Some(open) = self.byte_at(after, b'(') else {
                return;
            };
            let pos = self.skip_space(open);
            let Some((binding, next)) = self.identifier_at(pos) else {
                return;
            };
            let binding = binding.to_owned();
            let Some(close) = self.byte_at(next, b')') else {
                return;
            };
            let Some(dot) = self.byte_at(close, b'.') else {
                return;
            };
            if self.word_at(dot, "forEach").is_some()
                && let Some(specifier) = self.bindings.get(&binding).cloned() {
                    self.add_reexport(specifier);
                }
        }
    }

    /// `__exportStar(require('x'), exports)`.
    fn export_star(&mut self, end: usize) {
        let Some(open) = self.byte_at(end, b'(') else {
            return;
        };
        if let Some((specifier, _)) = self.require_call(open) {
            self.add_reexport(specifier);
        }
    }

    /// `name = require('x')` and `name = wrapper(require('x'))`.
    fn binding(&mut self, word: &str, end: usize) {
        let Some(after) = self.assignment_at(end) else {
            return;
        };
        if let Some((specifier, _)) = self.require_call(after) {
            self.bindings.insert(word.to_owned(), specifier);
            return;
        }
        let pos = self.skip_space(after);
        let Some((wrapper, next)) = self.identifier_at(pos) else {
            return;
        };
        if !IMPORT_WRAPPERS.contains(&wrapper) {
            return;
        }
        let Some(open) = self.byte_at(next, b'(') else {
            return;
        };
        if let Some((specifier, _)) = self.require_call(open) {
            self.bindings.insert(word.to_owned(), specifier);
        }
    }
}

/// Defines the properties of the binding on the exports object.
pub fn register(scope: &mut dyn Scope, _environment: &Environment, exports: Value) -> JsResult<()> {
    scope.set_method(exports, "parse", 1, parse)
}

/// Converts the items to an array of strings.
fn string_array(scope: &mut dyn Scope, items: &[String]) -> JsResult<Value> {
    let mut values = Vec::with_capacity(items.len());
    for item in items {
        values.push(scope.string(item)?);
    }
    scope.new_array_from(&values)
}

/// `parse(source)`: returns `{ exports, reexports }`.
fn parse(scope: &mut dyn Scope, call: &CallInfo<'_>) -> JsResult<Value> {
    let value = call.arg(scope, 0);
    let Some(source) = scope.as_string(value) else {
        return Err(errors::invalid_arg_type(
            scope,
            "source",
            &["string"],
            value,
        ));
    };
    let analysis = analyze(&source);
    let result = scope.new_object()?;
    let names = string_array(scope, &analysis.exports)?;
    scope.set_named(result, "exports", names)?;
    let reexports = string_array(scope, &analysis.reexports)?;
    scope.set_named(result, "reexports", reexports)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::analyze;

    /// Returns the names of the exports of the source for the tests.
    fn names(source: &str) -> Vec<String> {
        analyze(source).exports
    }

    /// Covers the case: finds member assignments.
    #[test]
    fn finds_member_assignments() {
        let found = names("exports.a = 1; module.exports.b = 2; exports['c-d'] = 3;");
        assert_eq!(found, ["a", "b", "c-d"]);
    }

    /// Covers the case: ignores comparisons and member access.
    #[test]
    fn ignores_comparisons_and_member_access() {
        let found = names("if (exports.a == 1) {} other.exports.b = 2; x = exports.c;");
        assert!(found.is_empty());
    }

    /// Covers the case: finds define property.
    #[test]
    fn finds_define_property() {
        let found = names(
            "Object.defineProperty(exports, '__esModule', { value: true });\n\
             Object.defineProperty(module.exports, \"x\", { get() { return 1 } });",
        );
        assert_eq!(found, ["__esModule", "x"]);
    }

    /// Covers the case: reads the object literal.
    #[test]
    fn reads_the_object_literal() {
        let found = names(
            "module.exports = { a, b: 1, 'c': function () { return {x: 1} }, d() {}, e: [1, 2] };",
        );
        assert_eq!(found, ["a", "b", "c", "d", "e"]);
    }

    /// Covers the case: stops at an unsupported entry.
    #[test]
    fn stops_at_an_unsupported_entry() {
        let found = names("module.exports = { a, get b() { return 1 }, c };");
        assert_eq!(found, ["a"]);
    }

    /// Covers the case: finds reexports.
    #[test]
    fn finds_reexports() {
        let result = analyze(
            "module.exports = require('./one');\n\
             __exportStar(require('./two'), exports);\n\
             tslib.__exportStar(require(\"./three\"), exports);\n\
             module.exports = { ...require('./four') };",
        );
        assert_eq!(result.reexports, ["./one", "./two", "./three", "./four"]);
    }

    /// Covers the case: finds the babel reexport loop.
    #[test]
    fn finds_the_babel_reexport_loop() {
        let result = analyze(
            "var _x = _interopRequireWildcard(require('./x'));\n\
             Object.keys(_x).forEach(function (key) { exports[key] = _x[key]; });",
        );
        assert_eq!(result.reexports, ["./x"]);
    }

    /// Covers the case: skips strings comments templates and regular expressions.
    #[test]
    fn skips_strings_comments_templates_and_regular_expressions() {
        let found = names(
            "// exports.a = 1\n/* exports.b = 2 */ var s = 'exports.c = 3'; var t = `exports.d = ${1}`; var r = /exports.e = 4/; exports.f = 5;",
        );
        assert_eq!(found, ["f"]);
    }

    /// Covers the case: division is not a regular expression.
    #[test]
    fn division_is_not_a_regular_expression() {
        let found = names("var a = 4 / 2; exports.g = a / 2;");
        assert_eq!(found, ["g"]);
    }

    /// Covers the case: removes duplicates.
    #[test]
    fn removes_duplicates() {
        let found = names("exports.a = 1; exports.a = 2;");
        assert_eq!(found, ["a"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
