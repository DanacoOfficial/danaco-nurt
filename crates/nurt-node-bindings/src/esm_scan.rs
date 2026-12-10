// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/esm_scan.rs
// Responsibility:   Scanner of the static module requests and of top-level await in ES module source text.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Scanner of ES module source text.
//!
//! `ModuleWrap.getModuleRequests()` lists the static dependencies of a module
//! before the module is linked, and `hasTopLevelAwait` tells whether the module
//! suspends. The engine of this runtime links modules itself and does not
//! expose these facts, so [`scan`] reads them from the text. It recognises
//! `import ... from 'x'`, `import 'x'`, `export ... from 'x'` (with the
//! optional `with { ... }` or `assert { ... }` clause) at the top level of the
//! module, and the keyword `await` outside of every block, parenthesis and
//! arrow body. Comments, string literals, template literals and regular
//! expression literals are skipped. `import(...)` and `import.meta` are not
//! requests.

/// One static dependency of a module.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModuleRequest {
    /// The specifier as written in the source.
    pub specifier: String,
    /// The pairs of the import attributes clause, in source order.
    pub attributes: Vec<(String, String)>,
}

/// Result of [`scan`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    /// Static requests in the order of first appearance, with no duplicates.
    pub requests: Vec<ModuleRequest>,
    /// `true` when the module body uses `await` at the top level.
    pub top_level_await: bool,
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

/// Reads the static requests and the top-level await of `source`.
pub fn scan(source: &str) -> Scan {
    let mut scanner = Scanner {
        text: source,
        bytes: source.as_bytes(),
        pos: 0,
        brace: 0,
        paren: 0,
        regex_allowed: true,
        after_arrow: false,
        after_dot: false,
        templates: Vec::new(),
        out: Scan::default(),
    };
    scanner.run();
    scanner.out
}

struct Scanner<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
    brace: usize,
    paren: usize,
    regex_allowed: bool,
    after_arrow: bool,
    after_dot: bool,
    templates: Vec<usize>,
    out: Scan,
}

/// Returns whether the byte can be part of an identifier.
fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

impl Scanner<'_> {
    /// Returns the byte at the given offset from the current position when it exists.
    fn peek(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    /// Scans the whole source.
    fn run(&mut self) {
        while let Some(byte) = self.peek(0) {
            match byte {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                b'/' => self.slash(),
                _ => self.token(byte),
            }
        }
    }

    /// Handles the token that starts with the given byte.
    fn token(&mut self, byte: u8) {
        let was_arrow = std::mem::replace(&mut self.after_arrow, false);
        let was_dot = std::mem::replace(&mut self.after_dot, false);
        match byte {
            b'\'' | b'"' => {
                self.read_string(byte);
                self.regex_allowed = false;
            }
            b'`' => {
                self.pos += 1;
                self.template_body();
                self.regex_allowed = false;
            }
            b'{' => {
                self.brace += 1;
                self.pos += 1;
                self.regex_allowed = true;
            }
            b'}' => {
                if self.templates.last() == Some(&self.brace) {
                    self.templates.pop();
                    self.brace = self.brace.saturating_sub(1);
                    self.pos += 1;
                    self.template_body();
                    self.regex_allowed = false;
                } else {
                    self.brace = self.brace.saturating_sub(1);
                    self.pos += 1;
                    self.regex_allowed = true;
                }
            }
            b'(' => {
                self.paren += 1;
                self.pos += 1;
                self.regex_allowed = true;
            }
            b')' => {
                self.paren = self.paren.saturating_sub(1);
                self.pos += 1;
                self.regex_allowed = false;
            }
            b']' => {
                self.pos += 1;
                self.regex_allowed = false;
            }
            b'=' if self.peek(1) == Some(b'>') => {
                self.pos += 2;
                self.after_arrow = true;
                self.regex_allowed = true;
            }
            b'.' => {
                self.pos += 1;
                self.after_dot = true;
                self.regex_allowed = true;
            }
            b'0'..=b'9' => {
                while self.peek(0).is_some_and(is_word_byte) {
                    self.pos += 1;
                }
                self.regex_allowed = false;
            }
            _ if is_word_byte(byte) => self.word(was_arrow, was_dot),
            _ => {
                self.pos += 1;
                self.regex_allowed = true;
            }
        }
    }

    /// Handles the slash that starts a comment, a regular expression or a division.
    fn slash(&mut self) {
        match self.peek(1) {
            Some(b'/') => {
                while self.peek(0).is_some_and(|byte| byte != b'\n') {
                    self.pos += 1;
                }
            }
            Some(b'*') => {
                self.pos += 2;
                while self.pos < self.bytes.len() {
                    if self.peek(0) == Some(b'*') && self.peek(1) == Some(b'/') {
                        self.pos += 2;
                        return;
                    }
                    self.pos += 1;
                }
            }
            _ => {
                if self.regex_allowed {
                    self.skip_regex();
                    self.regex_allowed = false;
                } else {
                    self.pos += 1;
                    self.regex_allowed = true;
                }
                self.after_arrow = false;
                self.after_dot = false;
            }
        }
    }

    /// Skips the regular expression literal at the current position.
    fn skip_regex(&mut self) {
        self.pos += 1;
        let mut class = false;
        while let Some(byte) = self.peek(0) {
            match byte {
                b'\\' => self.pos += 1,
                b'[' => class = true,
                b']' => class = false,
                b'/' if !class => {
                    self.pos += 1;
                    break;
                }
                b'\n' => break,
                _ => {}
            }
            self.pos += 1;
        }
        while self.peek(0).is_some_and(is_word_byte) {
            self.pos += 1;
        }
    }

    /// Skips the body of a template literal.
    fn template_body(&mut self) {
        while let Some(byte) = self.peek(0) {
            match byte {
                b'\\' => self.pos += 2,
                b'`' => {
                    self.pos += 1;
                    return;
                }
                b'$' if self.peek(1) == Some(b'{') => {
                    self.pos += 2;
                    self.brace += 1;
                    self.templates.push(self.brace);
                    return;
                }
                _ => self.pos += 1,
            }
        }
    }

    /// Reads a quoted string at the cursor and returns its text.
    fn read_string(&mut self, quote: u8) -> String {
        self.pos += 1;
        let mut raw = Vec::new();
        while let Some(byte) = self.peek(0) {
            self.pos += 1;
            if byte == quote {
                break;
            }
            if byte == b'\\' {
                if let Some(next) = self.peek(0) {
                    raw.push(next);
                    self.pos += 1;
                }
                continue;
            }
            raw.push(byte);
        }
        String::from_utf8_lossy(&raw).into_owned()
    }

    /// Skips the white space at the current position.
    fn skip_space(&mut self) {
        loop {
            match self.peek(0) {
                Some(b' ' | b'\t' | b'\r' | b'\n') => self.pos += 1,
                Some(b'/') if self.peek(1) == Some(b'/') => {
                    while self.peek(0).is_some_and(|byte| byte != b'\n') {
                        self.pos += 1;
                    }
                }
                Some(b'/') if self.peek(1) == Some(b'*') => {
                    self.pos += 2;
                    while self.pos < self.bytes.len()
                        && !(self.peek(0) == Some(b'*') && self.peek(1) == Some(b'/'))
                    {
                        self.pos += 1;
                    }
                    self.pos = (self.pos + 2).min(self.bytes.len());
                }
                _ => return,
            }
        }
    }

    /// Reads the word at the current position and returns it.
    fn read_word(&mut self) -> &str {
        let start = self.pos;
        while self.peek(0).is_some_and(is_word_byte) {
            self.pos += 1;
        }
        &self.text[start..self.pos]
    }

    /// Handles the word at the current position, given whether it follows an arrow or a dot.
    fn word(&mut self, was_arrow: bool, was_dot: bool) {
        let start = self.pos;
        let word = self.read_word().to_owned();
        self.regex_allowed = REGEX_KEYWORDS.contains(&word.as_str());
        if was_dot || self.brace != 0 {
            return;
        }
        match word.as_str() {
            "await" if self.paren == 0 && !was_arrow => self.out.top_level_await = true,
            "import" => {
                self.skip_space();
                if !matches!(self.peek(0), Some(b'(' | b'.')) {
                    self.import_declaration();
                }
            }
            "export" => {
                self.skip_space();
                if matches!(self.peek(0), Some(b'{' | b'*')) {
                    self.export_from();
                }
            }
            _ => {}
        }
        if self.pos == start {
            self.pos += 1;
        }
    }

    /// Skips the braces and everything between them.
    fn skip_braces(&mut self) {
        let mut depth = 0usize;
        while let Some(byte) = self.peek(0) {
            match byte {
                b'{' => {
                    depth += 1;
                    self.pos += 1;
                }
                b'}' => {
                    self.pos += 1;
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return;
                    }
                }
                b'\'' | b'"' => {
                    self.read_string(byte);
                }
                _ => self.pos += 1,
            }
        }
    }

    /// Scans an import declaration and records its module request.
    fn import_declaration(&mut self) {
        loop {
            self.skip_space();
            match self.peek(0) {
                None | Some(b';') => return,
                Some(quote @ (b'\'' | b'"')) => {
                    let specifier = self.read_string(quote);
                    self.finish_request(specifier);
                    return;
                }
                Some(b'{') => self.skip_braces(),
                Some(byte) if is_word_byte(byte) => {
                    if self.read_word() == "from" {
                        self.skip_space();
                        if let Some(quote @ (b'\'' | b'"')) = self.peek(0) {
                            let specifier = self.read_string(quote);
                            self.finish_request(specifier);
                        }
                        return;
                    }
                }
                Some(_) => self.pos += 1,
            }
        }
    }

    /// Scans an export declaration with a source and records its module request.
    fn export_from(&mut self) {
        loop {
            self.skip_space();
            match self.peek(0) {
                None | Some(b';') => return,
                Some(b'{') => self.skip_braces(),
                Some(quote @ (b'\'' | b'"')) => {
                    self.read_string(quote);
                }
                Some(byte) if is_word_byte(byte) => {
                    if self.read_word() == "from" {
                        self.skip_space();
                        if let Some(quote @ (b'\'' | b'"')) = self.peek(0) {
                            let specifier = self.read_string(quote);
                            self.finish_request(specifier);
                        }
                        return;
                    }
                }
                Some(_) => self.pos += 1,
            }
        }
    }

    /// Finishes the module request for the given specifier, reading its import attributes.
    fn finish_request(&mut self, specifier: String) {
        self.skip_space();
        let mut attributes = Vec::new();
        let saved = self.pos;
        let keyword_is_attributes = {
            if self.peek(0).is_some_and(is_word_byte) {
                let word = self.read_word().to_owned();
                word == "with" || word == "assert"
            } else {
                false
            }
        };
        if keyword_is_attributes {
            self.skip_space();
            if self.peek(0) == Some(b'{') {
                self.pos += 1;
                self.read_attributes(&mut attributes);
            } else {
                self.pos = saved;
            }
        } else {
            self.pos = saved;
        }
        let request = ModuleRequest {
            specifier,
            attributes,
        };
        if !self.out.requests.contains(&request) {
            self.out.requests.push(request);
        }
    }

    /// Reads the import attributes into the given vector.
    fn read_attributes(&mut self, attributes: &mut Vec<(String, String)>) {
        loop {
            self.skip_space();
            let key = match self.peek(0) {
                None | Some(b'}') => {
                    self.pos = (self.pos + 1).min(self.bytes.len());
                    return;
                }
                Some(quote @ (b'\'' | b'"')) => self.read_string(quote),
                Some(byte) if is_word_byte(byte) => self.read_word().to_owned(),
                Some(_) => {
                    self.pos += 1;
                    continue;
                }
            };
            self.skip_space();
            if self.peek(0) == Some(b':') {
                self.pos += 1;
                self.skip_space();
            }
            if let Some(quote @ (b'\'' | b'"')) = self.peek(0) {
                let value = self.read_string(quote);
                attributes.push((key, value));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::scan;

    /// Returns the module specifiers requested by the source.
    fn specifiers(source: &str) -> Vec<String> {
        scan(source)
            .requests
            .into_iter()
            .map(|request| request.specifier)
            .collect()
    }

    /// Covers the case: finds import forms.
    #[test]
    fn finds_import_forms() {
        let found = specifiers(
            "import a from './a.js';\nimport { b, c as d } from \"./b.js\";\nimport * as e from 'e';\nimport './side.js'\nimport f, { g } from 'f'\n",
        );
        assert_eq!(found, ["./a.js", "./b.js", "e", "./side.js", "f"]);
    }

    /// Covers the case: finds reexports.
    #[test]
    fn finds_reexports() {
        let found = specifiers(
            "export * from './x.js';\nexport * as ns from './y.js';\nexport { a, b as c } from './z.js';",
        );
        assert_eq!(found, ["./x.js", "./y.js", "./z.js"]);
    }

    /// Covers the case: ignores dynamic import and meta.
    #[test]
    fn ignores_dynamic_import_and_meta() {
        let found = specifiers("const m = import('./a.js'); const u = import.meta.url;");
        assert!(found.is_empty());
    }

    /// Covers the case: skips comments strings and templates.
    #[test]
    fn skips_comments_strings_and_templates() {
        let found = specifiers(
            "// import a from 'no'\n/* import b from 'no' */\nconst s = \"import c from 'no'\";\nconst t = `import d from 'no' ${1 + 1}`;\nimport real from 'yes';",
        );
        assert_eq!(found, ["yes"]);
    }

    /// Covers the case: deduplicates requests.
    #[test]
    fn deduplicates_requests() {
        let found = specifiers("import a from 'x'; export { b } from 'x';");
        assert_eq!(found, ["x"]);
    }

    /// Covers the case: reads import attributes.
    #[test]
    fn reads_import_attributes() {
        let result = scan("import data from './d.json' with { type: 'json' };");
        assert_eq!(result.requests.len(), 1);
        assert_eq!(
            result.requests[0].attributes,
            [("type".to_owned(), "json".to_owned())]
        );
    }

    /// Covers the case: ignores imports inside blocks.
    #[test]
    fn ignores_imports_inside_blocks() {
        let found = specifiers("function f() { return 'import a from \"no\"'; }\nimport 'yes';");
        assert_eq!(found, ["yes"]);
    }

    /// Covers the case: detects top level await.
    #[test]
    fn detects_top_level_await() {
        assert!(scan("const x = await fetchIt();").top_level_await);
        assert!(scan("for await (const x of y) {}").top_level_await);
        assert!(scan("await 1;").top_level_await);
    }

    /// Covers the case: nested await is not top level.
    #[test]
    fn nested_await_is_not_top_level() {
        assert!(!scan("async function f() { await 1; }").top_level_await);
        assert!(!scan("const g = async () => await 1;").top_level_await);
        assert!(!scan("const h = async (x) => { await x; };").top_level_await);
        assert!(!scan("o.await = 1;").top_level_await);
    }

    /// Covers the case: regular expressions do not hide requests.
    #[test]
    fn regular_expressions_do_not_hide_requests() {
        let found = specifiers("const r = /['\"]/g;\nimport 'after';");
        assert_eq!(found, ["after"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
