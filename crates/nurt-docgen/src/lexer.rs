// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-docgen::lexer
// Responsibility:   Lexer for programs in variant A of the language.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Lexer for programs in variant A of the language.
//!
//! The lexer serves the static check of documentation examples. It follows
//! the lexical rules of the grammar: texts, raw texts, regular expressions,
//! numbers with units, ranges, references, operators and brackets.

/// Kind of a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// Identifier or dotted command name, including keywords such as `and`.
    Word(String),
    /// Text literal, with the unescaped content as written between the quotes.
    Text(String),
    /// Bytes literal `b"…"`, with the content as written between the quotes.
    Bytes(String),
    /// Regular expression literal; the flags are not kept.
    Regex(String),
    /// Integer literal.
    Int(String),
    /// Decimal number literal.
    Number(String),
    /// Size literal such as `10mb`.
    Size(String),
    /// Duration literal such as `1h30m`.
    Duration(String),
    /// Range literal such as `1..5` or `..9`.
    Range(String),
    /// Reference to a named result, such as `@recent` or `@x.path`.
    Reference(String),
    /// Opening or closing bracket, comma or colon.
    Punct(char),
    /// Pipeline operator `|>`.
    Pipe,
    /// Operator such as `==`, `+` or `~`.
    Operator(String),
    /// Line break.
    Newline,
}

/// Token with the information whether whitespace precedes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// Kind of the token.
    pub kind: Kind,
    /// Whitespace precedes the token.
    pub space_before: bool,
}

/// Size units accepted after a number.
const SIZE_UNITS: &[&str] = &["b", "kb", "mb", "gb", "tb", "kib", "mib", "gib", "tib"];
/// Duration units accepted after a number.
const DURATION_UNITS: &[&str] = &["ms", "s", "m", "h", "d", "w"];

struct Lexer {
    chars: Vec<char>,
    pos: usize,
    tokens: Vec<Token>,
    problems: Vec<String>,
}

/// Splits a program into tokens.
///
/// Returns the tokens and the lexical problems found; a program with
/// problems has an incomplete token list.
#[must_use]
pub fn tokenize(program: &str) -> (Vec<Token>, Vec<String>) {
    let mut lexer = Lexer {
        chars: program.chars().collect(),
        pos: 0,
        tokens: Vec::new(),
        problems: Vec::new(),
    };
    lexer.run();
    (lexer.tokens, lexer.problems)
}

/// Reports whether the character can start an identifier.
fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

/// Reports whether the character can continue an identifier.
fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

impl Lexer {
    /// Returns the character at the offset from the position.
    fn peek(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    /// Appends the token.
    fn push(&mut self, kind: Kind, space_before: bool) {
        self.tokens.push(Token { kind, space_before });
    }

    /// Tokenizes the whole text.
    fn run(&mut self) {
        let mut space = true;
        while let Some(c) = self.peek(0) {
            if c == '\n' {
                self.push(Kind::Newline, space);
                self.pos += 1;
                space = true;
            } else if c.is_whitespace() {
                self.pos += 1;
                space = true;
            } else if c == '#' {
                while self.peek(0).is_some_and(|x| x != '\n') {
                    self.pos += 1;
                }
            } else {
                if !self.token(c, space) {
                    return;
                }
                space = false;
            }
        }
    }

    /// Scans the token that starts with the character.
    fn token(&mut self, c: char, space: bool) -> bool {
        match c {
            '"' => self.text(space),
            '/' if self.regex_start(space) => self.regex(space),
            '|' if self.peek(1) == Some('>') => {
                self.pos += 2;
                self.push(Kind::Pipe, space);
                true
            }
            '@' => self.reference(space),
            '0'..='9' => self.number(space),
            '.' if self.peek(1) == Some('.') => self.number(space),
            c if is_ident_start(c) => self.word(space),
            '(' | ')' | '[' | ']' | '{' | '}' | ',' | ':' => {
                self.pos += 1;
                self.push(Kind::Punct(c), space);
                true
            }
            _ => self.operator(c, space),
        }
    }

    /// Scans a text token.
    fn text(&mut self, space: bool) -> bool {
        self.pos += 1;
        let mut content = String::new();
        while let Some(c) = self.peek(0) {
            self.pos += 1;
            match c {
                '"' => {
                    self.push(Kind::Text(content), space);
                    return true;
                }
                '\\' => {
                    content.push('\\');
                    if let Some(next) = self.peek(0) {
                        content.push(next);
                        self.pos += 1;
                    }
                }
                '\n' => break,
                _ => content.push(c),
            }
        }
        self.problems.push("unterminated text".to_string());
        false
    }

    /// Scans a raw text token.
    fn raw_text(&mut self, space: bool) -> bool {
        let start = self.pos;
        let mut offset = 1;
        while self.peek(offset) == Some('#') {
            offset += 1;
        }
        if self.peek(offset) != Some('"') {
            self.pos = start;
            return self.word_body(space);
        }
        let hashes = offset - 1;
        self.pos += offset + 1;
        let closing: Vec<char> = std::iter::once('"')
            .chain(std::iter::repeat_n('#', hashes))
            .collect();
        let mut content = String::new();
        while let Some(&current) = self.chars.get(self.pos) {
            if self
                .chars
                .get(self.pos..)
                .is_some_and(|rest| rest.starts_with(&closing))
            {
                self.pos += closing.len();
                self.push(Kind::Text(content), space);
                return true;
            }
            content.push(current);
            self.pos += 1;
        }
        self.problems.push("unterminated raw text".to_string());
        false
    }

    /// Reports whether a regular expression may start here.
    fn regex_start(&self, space: bool) -> bool {
        let before_ok = space
            || self.tokens.last().is_none_or(|t| {
                matches!(
                    t.kind,
                    Kind::Punct('(' | '[' | '{' | ',' | ':') | Kind::Operator(_) | Kind::Pipe
                )
            });
        before_ok && self.peek(1).is_some_and(|c| !c.is_whitespace())
    }

    /// Scans a regular expression token.
    fn regex(&mut self, space: bool) -> bool {
        self.pos += 1;
        let mut content = String::new();
        while let Some(c) = self.peek(0) {
            self.pos += 1;
            match c {
                '\\' => {
                    content.push('\\');
                    if let Some(next) = self.peek(0) {
                        content.push(next);
                        self.pos += 1;
                    }
                }
                '/' => {
                    while self.peek(0).is_some_and(|f| "imsx".contains(f)) {
                        self.pos += 1;
                    }
                    self.push(Kind::Regex(content), space);
                    return true;
                }
                '\n' => break,
                _ => content.push(c),
            }
        }
        self.problems
            .push("unterminated regular expression".to_string());
        false
    }

    /// Scans a reference token.
    fn reference(&mut self, space: bool) -> bool {
        self.pos += 1;
        let mut name = String::new();
        while let Some(c) = self.peek(0) {
            if is_ident_char(c) || (c == '.' && self.peek(1).is_some_and(is_ident_start)) {
                name.push(c);
                self.pos += 1;
            } else if !self.quoted_field(&mut name) {
                break;
            }
        }
        if name.is_empty() {
            self.problems.push("reference without a name".to_string());
            return false;
        }
        self.push(Kind::Reference(name), space);
        true
    }

    /// Scans a number token.
    fn number(&mut self, space: bool) -> bool {
        let start = self.pos;
        if self.peek(0) == Some('.') {
            self.pos += 2;
            let digits = self.digits();
            self.push(Kind::Range(format!("..{digits}")), space);
            return true;
        }
        let whole = self.digits();
        if self.peek(0) == Some('.') && self.peek(1) == Some('.') {
            self.pos += 2;
            let end = self.digits();
            self.push(Kind::Range(format!("{whole}..{end}")), space);
            return true;
        }
        let mut text = whole;
        let mut decimal = false;
        if self.peek(0) == Some('.') && self.peek(1).is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
            text.push('.');
            text.push_str(&self.digits());
            decimal = true;
        }
        let unit = self.unit_letters();
        if unit.is_empty() {
            let kind = if decimal {
                Kind::Number(text)
            } else {
                Kind::Int(text)
            };
            self.push(kind, space);
            return true;
        }
        self.classify_unit(&text, &unit, start, space)
    }

    /// Classifies the number with the unit.
    fn classify_unit(&mut self, number: &str, unit: &str, start: usize, space: bool) -> bool {
        let literal = format!("{number}{unit}");
        if SIZE_UNITS.contains(&unit) {
            self.push(Kind::Size(literal), space);
            return true;
        }
        if DURATION_UNITS.contains(&unit) {
            let mut full = literal;
            while self.peek(0).is_some_and(|c| c.is_ascii_digit()) {
                let more = self.digits();
                let next_unit = self.unit_letters();
                if !DURATION_UNITS.contains(&next_unit.as_str()) {
                    self.problems
                        .push(format!("invalid duration near {more}{next_unit}"));
                    return false;
                }
                full.push_str(&format!("{more}{next_unit}"));
            }
            self.push(Kind::Duration(full), space);
            return true;
        }
        let text: String = self
            .chars
            .get(start..self.pos)
            .unwrap_or_default()
            .iter()
            .collect();
        self.problems.push(format!("invalid number or unit {text}"));
        false
    }

    /// Reads the digits.
    fn digits(&mut self) -> String {
        let mut digits = String::new();
        while let Some(c) = self.peek(0) {
            if c.is_ascii_digit() || c == '_' {
                digits.push(c);
                self.pos += 1;
            } else {
                break;
            }
        }
        digits
    }

    /// Reads the letters of the unit.
    fn unit_letters(&mut self) -> String {
        let mut unit = String::new();
        while let Some(c) = self.peek(0) {
            if c.is_ascii_lowercase() {
                unit.push(c);
                self.pos += 1;
            } else {
                break;
            }
        }
        unit
    }

    /// Scans a word token.
    fn word(&mut self, space: bool) -> bool {
        if self.peek(0) == Some('r') && matches!(self.peek(1), Some('"' | '#')) {
            return self.raw_text(space);
        }
        if self.peek(0) == Some('b') && self.peek(1) == Some('"') {
            return self.bytes(space);
        }
        self.word_body(space)
    }

    /// Scans a bytes literal `b"…"`; its content follows the rules of a text.
    fn bytes(&mut self, space: bool) -> bool {
        self.pos += 1;
        if !self.text(space) {
            return false;
        }
        if let Some(Token {
            kind: Kind::Text(content),
            space_before,
        }) = self.tokens.pop()
        {
            self.push(Kind::Bytes(content), space_before);
        }
        true
    }

    /// Scans the body of a word.
    fn word_body(&mut self, space: bool) -> bool {
        let mut name = String::new();
        while let Some(c) = self.peek(0) {
            let dotted = c == '.' && self.peek(1).is_some_and(is_ident_start) && !name.is_empty();
            if is_ident_char(c) || dotted {
                name.push(c);
                self.pos += 1;
            } else if name.is_empty() || !self.quoted_field(&mut name) {
                break;
            }
        }
        self.push(Kind::Word(name), space);
        true
    }

    /// Reads a field name in quotation marks after a dot (`properties."IsActive"`)
    /// into `name`; false when the text at the position is not one.
    fn quoted_field(&mut self, name: &mut String) -> bool {
        if self.peek(0) != Some('.') || self.peek(1) != Some('"') {
            return false;
        }
        let mut offset = 2;
        let mut field = String::from(".\"");
        loop {
            match self.peek(offset) {
                Some('"') => {
                    field.push('"');
                    break;
                }
                Some('\\') => {
                    let Some(next) = self.peek(offset + 1) else {
                        return false;
                    };
                    field.push('\\');
                    field.push(next);
                    offset += 2;
                    continue;
                }
                Some(c) if c != '\n' => field.push(c),
                _ => return false,
            }
            offset += 1;
        }
        self.pos += offset + 1;
        name.push_str(&field);
        true
    }

    /// Scans an operator token.
    fn operator(&mut self, c: char, space: bool) -> bool {
        let two: String = [c, self.peek(1).unwrap_or(' ')].iter().collect();
        if matches!(two.as_str(), "==" | "!=" | "<=" | ">=" | "!~") {
            self.pos += 2;
            self.push(Kind::Operator(two), space);
            return true;
        }
        if matches!(c, '<' | '>' | '~' | '+' | '-' | '*' | '/' | '%' | '=') {
            self.pos += 1;
            self.push(Kind::Operator(c.to_string()), space);
            return true;
        }
        self.problems.push(format!("unexpected character {c}"));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the kinds of the tokens of the program for the tests.
    fn kinds(program: &str) -> Vec<Kind> {
        let (tokens, problems) = tokenize(program);
        assert!(problems.is_empty(), "{problems:?}");
        tokens.into_iter().map(|t| t.kind).collect()
    }

    /// Covers the case: lexes command text and named argument.
    #[test]
    fn lexes_command_text_and_named_argument() {
        assert_eq!(
            kinds("find \"/a\" glob: \"*.go\""),
            vec![
                Kind::Word("find".into()),
                Kind::Text("/a".into()),
                Kind::Word("glob".into()),
                Kind::Punct(':'),
                Kind::Text("*.go".into()),
            ]
        );
    }

    /// Covers the case: lexes a bytes literal apart from a word that starts with b.
    #[test]
    fn lexes_a_bytes_literal_apart_from_a_word_that_starts_with_b() {
        assert_eq!(
            kinds("write \"/a\" data: b\"MZ\\x90\" mode: bin"),
            vec![
                Kind::Word("write".into()),
                Kind::Text("/a".into()),
                Kind::Word("data".into()),
                Kind::Punct(':'),
                Kind::Bytes("MZ\\x90".into()),
                Kind::Word("mode".into()),
                Kind::Punct(':'),
                Kind::Word("bin".into()),
            ]
        );
        let (_, problems) = tokenize("b\"open");
        assert_eq!(problems, ["unterminated text"]);
    }

    /// Covers the case: lexes regex after space and division between spaces.
    #[test]
    fn lexes_regex_after_space_and_division_between_spaces() {
        assert_eq!(
            kinds("search /a\\(/i"),
            vec![Kind::Word("search".into()), Kind::Regex("a\\(".into())]
        );
        assert_eq!(
            kinds("size / 2"),
            vec![
                Kind::Word("size".into()),
                Kind::Operator("/".into()),
                Kind::Int("2".into())
            ]
        );
    }

    /// Covers the case: lexes sizes durations and ranges.
    #[test]
    fn lexes_sizes_durations_and_ranges() {
        assert_eq!(
            kinds("1mb 1h30m 1.5gib 3..5 ..9 40.. 7"),
            vec![
                Kind::Size("1mb".into()),
                Kind::Duration("1h30m".into()),
                Kind::Size("1.5gib".into()),
                Kind::Range("3..5".into()),
                Kind::Range("..9".into()),
                Kind::Range("40..".into()),
                Kind::Int("7".into()),
            ]
        );
    }

    /// Covers the case: lexes raw text with hashes.
    #[test]
    fn lexes_raw_text_with_hashes() {
        assert_eq!(
            kinds("r#\"import \"fmt\"\"#"),
            vec![Kind::Text("import \"fmt\"".into())]
        );
    }

    /// Covers the case: lexes pipe reference and comment.
    #[test]
    fn lexes_pipe_reference_and_comment() {
        assert_eq!(
            kinds("@x.path |> count # note"),
            vec![
                Kind::Reference("x.path".into()),
                Kind::Pipe,
                Kind::Word("count".into())
            ]
        );
    }

    /// Covers the case: lexes dotted command names.
    #[test]
    fn lexes_dotted_command_names() {
        assert_eq!(kinds("git.status"), vec![Kind::Word("git.status".into())]);
    }

    /// Covers the case: reports unterminated text.
    #[test]
    fn reports_unterminated_text() {
        let (_, problems) = tokenize("find \"/a");
        assert_eq!(problems, vec!["unterminated text"]);
    }

    /// Covers the case: reports unknown unit.
    #[test]
    fn reports_unknown_unit() {
        let (_, problems) = tokenize("first 10xx");
        assert_eq!(problems, vec!["invalid number or unit 10xx"]);
    }

    /// Covers the case: keeps multi byte text and skips multi byte comments.
    #[test]
    fn keeps_multi_byte_text_and_skips_multi_byte_comments() {
        assert_eq!(
            kinds("say \"za\u{17c}\u{f3}\u{142}\u{107} \u{1f600}\" # \u{17c}\u{f3}\u{142}"),
            vec![
                Kind::Word("say".into()),
                Kind::Text("za\u{17c}\u{f3}\u{142}\u{107} \u{1f600}".into())
            ]
        );
    }

    /// Covers the case: rejects non ascii identifiers.
    #[test]
    fn rejects_non_ascii_identifiers() {
        let (_, problems) = tokenize("\u{142}\u{f3}d\u{17a}");
        assert_eq!(problems, vec!["unexpected character \u{142}"]);
    }

    /// Covers the case: crlf gives one newline token per line.
    #[test]
    fn crlf_gives_one_newline_token_per_line() {
        let (tokens, problems) = tokenize("count\r\ncount\r\n");
        assert!(problems.is_empty());
        let newlines = tokens
            .iter()
            .filter(|token| token.kind == Kind::Newline)
            .count();
        assert_eq!(newlines, 2);
    }

    /// Covers the case: keeps escapes of text as written.
    #[test]
    fn keeps_escapes_of_text_as_written() {
        assert_eq!(
            kinds("say \"a\\\"b\\\\\""),
            vec![Kind::Word("say".into()), Kind::Text("a\\\"b\\\\".into())]
        );
    }

    /// Covers the case: reports unterminated raw text regex and empty reference.
    #[test]
    fn reports_unterminated_raw_text_regex_and_empty_reference() {
        assert_eq!(tokenize("r#\"abc\"").1, vec!["unterminated raw text"]);
        assert_eq!(
            tokenize("search /abc").1,
            vec!["unterminated regular expression"]
        );
        assert_eq!(tokenize("@ x").1, vec!["reference without a name"]);
        assert_eq!(tokenize("a | b").1, vec!["unexpected character |"]);
    }

    /// Covers the case: reports invalid duration parts.
    #[test]
    fn reports_invalid_duration_parts() {
        assert_eq!(tokenize("1h30").1, vec!["invalid duration near 30"]);
    }

    /// Covers the case: marks whitespace before tokens.
    #[test]
    fn marks_whitespace_before_tokens() {
        let (tokens, _) = tokenize("ago(1h)");
        assert!(!tokens[1].space_before);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
