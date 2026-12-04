// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::parser::word
// Responsibility:   Parsing of words, quoting and expansions.
// Dependencies:     ast, parser
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parsing of words, quoting and expansions.

use super::Parser;
use crate::ast::{List, ParamExp, ParamOp, ReplaceAnchor, Subscript, Word, WordPart};
use crate::dialect::Dialect;
use crate::error::ParseError;

/// Where the reading of a word stops.
#[derive(Debug, Clone)]
pub(super) enum Stop {
    /// A word of a command: blanks and the operator characters end it.
    Meta,
    /// A word inside `[[ ]]`.
    Cond,
    /// The regular expression after `=~`: only a blank outside parentheses
    /// ends it.
    Regex,
    /// Any of the characters, when they are not quoted.
    Chars(Vec<char>),
    /// The end of the text.
    End,
}

fn flush(parts: &mut Vec<WordPart>, literal: &mut String) {
    if !literal.is_empty() {
        parts.push(WordPart::Literal(std::mem::take(literal)));
    }
}

impl Parser {
    pub(super) fn parse_word(&mut self) -> Result<Word, ParseError> {
        let parts = self.parse_parts(&Stop::Meta, false, false)?;
        Ok(Word::new(parts))
    }

    /// Parses `text` as the inside of double quotes: the form of an
    /// arithmetic expression or of a subscript.
    pub(super) fn sub_word(&self, text: &str) -> Result<Word, ParseError> {
        let mut sub = self.sub(text);
        let parts = sub.parse_parts(&Stop::End, true, false)?;
        Ok(Word::new(parts))
    }

    fn extglob_open(&self, literal: &str) -> bool {
        self.dialect == Dialect::Bash
            && literal
                .chars()
                .last()
                .is_some_and(|c| matches!(c, '?' | '*' | '+' | '@' | '!'))
    }

    fn is_stop(
        &self,
        stop: &Stop,
        c: char,
        literal: &str,
        at_start: bool,
        depth: &mut usize,
    ) -> bool {
        match stop {
            Stop::End => false,
            Stop::Chars(set) => set.contains(&c),
            Stop::Meta | Stop::Cond => match c {
                ' ' | '\t' | '\n' | ';' | '&' | '|' | ')' => true,
                '(' => !self.extglob_open(literal),
                '<' | '>' => {
                    !(at_start
                        && literal.is_empty()
                        && self.dialect == Dialect::Bash
                        && self.peek_at(1) == Some('('))
                }
                _ => false,
            },
            Stop::Regex => match c {
                ' ' | '\t' | '\n' => *depth == 0,
                '(' => {
                    *depth += 1;
                    false
                }
                ')' => {
                    if *depth == 0 {
                        true
                    } else {
                        *depth -= 1;
                        false
                    }
                }
                _ => false,
            },
        }
    }

    /// Reads the parts of a word up to the end given by `stop`.
    ///
    /// `quoted` is true inside double quotes, where single quotes are ordinary
    /// characters. `assignment` allows a tilde after a colon.
    pub(super) fn parse_parts(
        &mut self,
        stop: &Stop,
        quoted: bool,
        assignment: bool,
    ) -> Result<Vec<WordPart>, ParseError> {
        let mut parts: Vec<WordPart> = Vec::new();
        let mut literal = String::new();
        let mut depth = 0_usize;
        while let Some(c) = self.peek() {
            if self.is_stop(stop, c, &literal, parts.is_empty(), &mut depth) {
                break;
            }
            match c {
                '\\' => self.parse_backslash(quoted, &mut parts, &mut literal),
                '\'' if !quoted => {
                    flush(&mut parts, &mut literal);
                    self.bump();
                    let text = self.read_single_quoted()?;
                    parts.push(WordPart::SingleQuoted(text));
                }
                '"' => {
                    if self.heredoc_mode {
                        literal.push('"');
                        self.bump();
                    } else {
                        flush(&mut parts, &mut literal);
                        let part = self.parse_double_quoted()?;
                        parts.push(part);
                    }
                }
                '$' => self.parse_dollar(quoted, &mut parts, &mut literal)?,
                '`' => {
                    flush(&mut parts, &mut literal);
                    let list = self.parse_backquote(quoted)?;
                    parts.push(WordPart::CommandSub(list));
                }
                '~' if !quoted
                    && ((parts.is_empty() && literal.is_empty())
                        || (assignment && literal.ends_with(':'))) =>
                {
                    if let Some(prefix) = self.try_tilde(assignment) {
                        flush(&mut parts, &mut literal);
                        parts.push(WordPart::Tilde(prefix));
                    } else {
                        literal.push('~');
                        self.bump();
                    }
                }
                '(' if !quoted && self.extglob_open(&literal) => {
                    self.parse_extglob_group(&mut parts, &mut literal)?;
                }
                '<' | '>'
                    if !quoted
                        && matches!(stop, Stop::Meta | Stop::Cond)
                        && self.dialect == Dialect::Bash
                        && self.peek_at(1) == Some('(')
                        && parts.is_empty()
                        && literal.is_empty() =>
                {
                    self.bump();
                    self.bump();
                    let list = self.parse_nested_list()?;
                    parts.push(WordPart::ProcessSub {
                        output: c == '>',
                        list,
                    });
                }
                _ => {
                    literal.push(c);
                    self.bump();
                }
            }
        }
        flush(&mut parts, &mut literal);
        Ok(parts)
    }

    fn parse_backslash(&mut self, quoted: bool, parts: &mut Vec<WordPart>, literal: &mut String) {
        self.bump();
        match self.peek() {
            None => literal.push('\\'),
            Some('\n') => {
                self.bump();
            }
            Some(next) => {
                if quoted {
                    let escapable = matches!(next, '$' | '`' | '\\')
                        || (next == '"' && !self.heredoc_mode)
                        || (self.brace_quoted > 0 && matches!(next, '}' | '/'));
                    if escapable {
                        literal.push(next);
                        self.bump();
                    } else {
                        literal.push('\\');
                    }
                } else {
                    flush(parts, literal);
                    parts.push(WordPart::Escaped(next.to_string()));
                    self.bump();
                }
            }
        }
    }

    fn read_single_quoted(&mut self) -> Result<String, ParseError> {
        let mut text = String::new();
        loop {
            match self.bump() {
                None => return Err(self.quote_error('\'')),
                Some('\'') => return Ok(text),
                Some(c) => text.push(c),
            }
        }
    }

    fn parse_double_quoted(&mut self) -> Result<WordPart, ParseError> {
        self.bump();
        let parts = self.parse_parts(&Stop::Chars(vec!['"']), true, false)?;
        if self.peek() != Some('"') {
            return Err(self.quote_error('"'));
        }
        self.bump();
        Ok(WordPart::DoubleQuoted(parts))
    }

    fn try_tilde(&mut self, assignment: bool) -> Option<String> {
        let mut i = self.pos + 1;
        let mut prefix = String::new();
        while let Some(&c) = self.src.get(i) {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+') {
                prefix.push(c);
                i += 1;
            } else {
                break;
            }
        }
        let accepted = match self.src.get(i) {
            None => true,
            Some(&c) => {
                c == '/'
                    || (assignment && c == ':')
                    || matches!(
                        c,
                        ' ' | '\t' | '\n' | ';' | '&' | '|' | ')' | '(' | '<' | '>' | '}'
                    )
            }
        };
        if !accepted {
            return None;
        }
        self.jump(i);
        Some(prefix)
    }

    fn parse_extglob_group(
        &mut self,
        parts: &mut Vec<WordPart>,
        literal: &mut String,
    ) -> Result<(), ParseError> {
        literal.push('(');
        self.bump();
        flush(parts, literal);
        loop {
            let inner = self.parse_parts(&Stop::Chars(vec!['|', ')']), false, false)?;
            parts.extend(inner);
            match self.peek() {
                Some('|') => {
                    self.bump();
                    parts.push(WordPart::Literal("|".to_owned()));
                }
                Some(')') => {
                    self.bump();
                    parts.push(WordPart::Literal(")".to_owned()));
                    return Ok(());
                }
                _ => return Err(self.eof_error()),
            }
        }
    }

    pub(super) fn parse_nested_list(&mut self) -> Result<List, ParseError> {
        self.depth += 1;
        self.check_depth()?;
        let items = self.parse_items(&[], false)?;
        self.skip_newlines();
        if self.peek() != Some(')') {
            return Err(self.token_err());
        }
        self.bump();
        self.depth -= 1;
        Ok(List { items })
    }

    fn parse_backquote(&mut self, quoted: bool) -> Result<List, ParseError> {
        self.bump();
        let mut raw = String::new();
        loop {
            match self.bump() {
                None => return Err(self.quote_error('`')),
                Some('`') => break,
                Some('\\') => match self.peek() {
                    Some(next) if matches!(next, '`' | '\\' | '$') || (next == '"' && quoted) => {
                        raw.push(next);
                        self.bump();
                    }
                    _ => raw.push('\\'),
                },
                Some(c) => raw.push(c),
            }
        }
        let mut sub = self.sub(&raw);
        let items = sub.parse_items(&[], false)?;
        if sub.peek().is_some() {
            return Err(sub.token_err());
        }
        Ok(List { items })
    }

    /// Returns the index of the first `)` of the `))` that closes an
    /// arithmetic expression whose text starts at `start`.
    pub(super) fn scan_double_paren(&self, start: usize) -> Option<usize> {
        let mut i = start;
        let mut depth = 0_usize;
        while let Some(&c) = self.src.get(i) {
            match c {
                '\\' => i += 1,
                '\'' => {
                    i += 1;
                    while let Some(&d) = self.src.get(i) {
                        if d == '\'' {
                            break;
                        }
                        i += 1;
                    }
                }
                '"' => {
                    i += 1;
                    while let Some(&d) = self.src.get(i) {
                        if d == '\\' {
                            i += 1;
                        } else if d == '"' {
                            break;
                        }
                        i += 1;
                    }
                }
                '(' => depth += 1,
                ')' => {
                    if depth == 0 {
                        return (self.src.get(i + 1) == Some(&')')).then_some(i);
                    }
                    depth -= 1;
                }
                _ => {}
            }
            i += 1;
        }
        None
    }

    fn parse_dollar(
        &mut self,
        quoted: bool,
        parts: &mut Vec<WordPart>,
        literal: &mut String,
    ) -> Result<(), ParseError> {
        let bash = self.dialect == Dialect::Bash;
        match self.peek_at(1) {
            Some('(') => {
                flush(parts, literal);
                if self.peek_at(2) == Some('(')
                    && let Some(end) = self.scan_double_paren(self.pos + 3)
                {
                    let text: String = self.src[self.pos + 3..end].iter().collect();
                    self.jump(end + 2);
                    let expression = self.sub_word(&text)?;
                    parts.push(WordPart::Arith(expression));
                    return Ok(());
                }
                self.bump();
                self.bump();
                let list = self.parse_nested_list()?;
                parts.push(WordPart::CommandSub(list));
            }
            Some('{') => {
                flush(parts, literal);
                self.bump();
                self.bump();
                let expansion = self.parse_param_brace(quoted)?;
                parts.push(WordPart::Param(Box::new(expansion)));
            }
            Some('\'') if !quoted && bash => {
                flush(parts, literal);
                self.bump();
                self.bump();
                let text = self.read_ansi_c()?;
                parts.push(WordPart::AnsiC(text));
            }
            Some('"') if !quoted && bash => {
                flush(parts, literal);
                self.bump();
                let part = self.parse_double_quoted()?;
                parts.push(part);
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                flush(parts, literal);
                self.bump();
                let mut name = String::new();
                while let Some(d) = self.peek() {
                    if d.is_ascii_alphanumeric() || d == '_' {
                        name.push(d);
                        self.bump();
                    } else {
                        break;
                    }
                }
                parts.push(simple_param(name));
            }
            Some(c)
                if c.is_ascii_digit() || matches!(c, '@' | '*' | '#' | '?' | '-' | '$' | '!') =>
            {
                flush(parts, literal);
                self.bump();
                self.bump();
                parts.push(simple_param(c.to_string()));
            }
            _ => {
                literal.push('$');
                self.bump();
            }
        }
        Ok(())
    }

    fn bad_substitution(&self) -> ParseError {
        if self.peek().is_none() {
            self.eof_error()
        } else {
            self.error("bad substitution")
        }
    }

    fn read_param_name(&mut self) -> Result<String, ParseError> {
        let mut name = String::new();
        match self.peek() {
            Some(c) if c.is_ascii_digit() => {
                while let Some(d) = self.peek() {
                    if d.is_ascii_digit() {
                        name.push(d);
                        self.bump();
                    } else {
                        break;
                    }
                }
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                while let Some(d) = self.peek() {
                    if d.is_ascii_alphanumeric() || d == '_' {
                        name.push(d);
                        self.bump();
                    } else {
                        break;
                    }
                }
            }
            Some(c) if matches!(c, '@' | '*' | '#' | '?' | '-' | '$' | '!') => {
                name.push(c);
                self.bump();
            }
            _ => return Err(self.bad_substitution()),
        }
        Ok(name)
    }

    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    fn parse_param_brace(&mut self, quoted: bool) -> Result<ParamExp, ParseError> {
        let mut length = false;
        let mut indirect = false;
        if let (Some(first), Some(second)) = (self.peek(), self.peek_at(1)) {
            let name_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '@' | '*');
            if first == '#' && second != '}' && name_char(second) {
                length = true;
                self.bump();
            } else if first == '!'
                && second != '}'
                && name_char(second)
                && self.dialect == Dialect::Bash
            {
                indirect = true;
                self.bump();
            }
        }
        let name = self.read_param_name()?;
        let mut subscript = None;
        if self.dialect == Dialect::Bash && self.peek() == Some('[') {
            self.bump();
            let parts = self.parse_parts(&Stop::Chars(vec![']']), false, false)?;
            if self.peek() != Some(']') {
                return Err(self.bad_substitution());
            }
            self.bump();
            let special = match parts.as_slice() {
                [WordPart::Literal(text)] if text == "@" => Some(Subscript::At),
                [WordPart::Literal(text)] if text == "*" => Some(Subscript::Star),
                _ => None,
            };
            subscript = Some(special.unwrap_or_else(|| Subscript::Index(Word::new(parts))));
        }
        let op = if length {
            ParamOp::Length
        } else if indirect
            && self.peek() == Some('}')
            && matches!(subscript, Some(Subscript::At | Subscript::Star))
        {
            ParamOp::Keys {
                at: matches!(subscript, Some(Subscript::At)),
            }
        } else if indirect
            && subscript.is_none()
            && matches!(self.peek(), Some('*' | '@'))
            && self.peek_at(1) == Some('}')
        {
            let at = self.peek() == Some('@');
            self.bump();
            ParamOp::NamesWithPrefix { at }
        } else {
            if quoted {
                self.brace_quoted += 1;
            }
            let op = self.parse_param_operator(quoted);
            if quoted {
                self.brace_quoted -= 1;
            }
            op?
        };
        if self.peek() != Some('}') {
            return Err(self.bad_substitution());
        }
        self.bump();
        let indirect =
            indirect && !matches!(op, ParamOp::Keys { .. } | ParamOp::NamesWithPrefix { .. });
        Ok(ParamExp {
            name,
            subscript,
            indirect,
            op,
        })
    }

    fn parse_brace_word(&mut self, quoted: bool) -> Result<Word, ParseError> {
        let parts = self.parse_parts(&Stop::Chars(vec!['}']), quoted, false)?;
        Ok(Word::new(parts))
    }

    fn parse_param_operator(&mut self, quoted: bool) -> Result<ParamOp, ParseError> {
        let Some(c) = self.peek() else {
            return Err(self.eof_error());
        };
        match c {
            '}' => Ok(ParamOp::Value),
            ':' => match self.peek_at(1) {
                Some(op @ ('-' | '=' | '?' | '+')) => {
                    self.bump();
                    self.bump();
                    let word = self.parse_brace_word(quoted)?;
                    Ok(conditional_operator(op, true, word))
                }
                _ => {
                    self.bump();
                    let offset =
                        Word::new(self.parse_parts(&Stop::Chars(vec![':', '}']), true, false)?);
                    let length = if self.peek() == Some(':') {
                        self.bump();
                        Some(Word::new(self.parse_parts(
                            &Stop::Chars(vec!['}']),
                            true,
                            false,
                        )?))
                    } else {
                        None
                    };
                    Ok(ParamOp::Substring { offset, length })
                }
            },
            '-' | '=' | '?' | '+' => {
                self.bump();
                let word = self.parse_brace_word(quoted)?;
                Ok(conditional_operator(c, false, word))
            }
            '#' | '%' => {
                self.bump();
                let longest = self.peek() == Some(c);
                if longest {
                    self.bump();
                }
                let pattern = self.parse_brace_word(quoted)?;
                Ok(if c == '#' {
                    ParamOp::TrimPrefix { longest, pattern }
                } else {
                    ParamOp::TrimSuffix { longest, pattern }
                })
            }
            '/' => {
                self.bump();
                let mut all = false;
                let mut anchor = ReplaceAnchor::None;
                match self.peek() {
                    Some('/') => {
                        all = true;
                        self.bump();
                    }
                    Some('#') => {
                        anchor = ReplaceAnchor::Start;
                        self.bump();
                    }
                    Some('%') => {
                        anchor = ReplaceAnchor::End;
                        self.bump();
                    }
                    _ => {}
                }
                let pattern =
                    Word::new(self.parse_parts(&Stop::Chars(vec!['/', '}']), quoted, false)?);
                let replacement = if self.peek() == Some('/') {
                    self.bump();
                    Some(Word::new(self.parse_parts(
                        &Stop::Chars(vec!['}']),
                        quoted,
                        false,
                    )?))
                } else {
                    None
                };
                Ok(ParamOp::Replace {
                    all,
                    anchor,
                    pattern,
                    replacement,
                })
            }
            '^' | ',' => {
                self.bump();
                let all = self.peek() == Some(c);
                if all {
                    self.bump();
                }
                let pattern = if self.peek() == Some('}') {
                    None
                } else {
                    Some(self.parse_brace_word(quoted)?)
                };
                Ok(ParamOp::CaseChange {
                    upper: c == '^',
                    all,
                    pattern,
                })
            }
            '@' => {
                self.bump();
                let Some(kind) = self.bump() else {
                    return Err(self.eof_error());
                };
                Ok(ParamOp::Transform(kind))
            }
            _ => Err(self.bad_substitution()),
        }
    }

    /// Reads the text of `$'...'` after the opening quote and decodes its escapes.
    fn read_ansi_c(&mut self) -> Result<String, ParseError> {
        match crate::ansic::decode(&self.src, self.pos, true) {
            Some((text, end)) => {
                self.jump(end);
                Ok(text)
            }
            None => Err(self.quote_error('\'')),
        }
    }
}

fn simple_param(name: String) -> WordPart {
    WordPart::Param(Box::new(ParamExp {
        name,
        subscript: None,
        indirect: false,
        op: ParamOp::Value,
    }))
}

fn conditional_operator(op: char, colon: bool, word: Word) -> ParamOp {
    match op {
        '-' => ParamOp::Default { colon, word },
        '=' => ParamOp::Assign { colon, word },
        '?' => ParamOp::Error { colon, word },
        _ => ParamOp::Alternative { colon, word },
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::{Command, ParamOp, Subscript, Word, WordPart};
    use crate::dialect::Dialect;
    use crate::parser::parse;

    fn words(text: &str) -> Vec<Word> {
        let program = parse(text, Dialect::Bash).unwrap();
        match &program.items[0].and_or.first.commands[0] {
            Command::Simple(simple) => simple.words.clone(),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn reads_quotes_and_escapes() {
        let w = words("echo 'a b' \"c $d\" e\\ f $'x\\ty'");
        assert_eq!(w[1].static_text().as_deref(), Some("a b"));
        assert!(matches!(w[2].parts[0], WordPart::DoubleQuoted(_)));
        assert_eq!(w[3].static_text().as_deref(), Some("e f"));
        assert_eq!(w[4].static_text().as_deref(), Some("x\ty"));
    }

    #[test]
    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    fn reads_parameter_forms() {
        let w = words("echo ${a:-b} ${#a} ${a[@]} ${a[1]} ${!a} ${a//x/y} ${a:1:2} ${a^^} ${a@Q}");
        let op = |index: usize| match &w[index].parts[0] {
            WordPart::Param(p) => p.clone(),
            other => panic!("unexpected {other:?}"),
        };
        assert!(matches!(op(1).op, ParamOp::Default { colon: true, .. }));
        assert!(matches!(op(2).op, ParamOp::Length));
        assert_eq!(op(3).subscript, Some(Subscript::At));
        assert!(matches!(op(4).subscript, Some(Subscript::Index(_))));
        assert!(op(5).indirect);
        assert!(matches!(op(6).op, ParamOp::Replace { all: true, .. }));
        assert!(matches!(op(7).op, ParamOp::Substring { .. }));
        assert!(matches!(
            op(8).op,
            ParamOp::CaseChange {
                upper: true,
                all: true,
                ..
            }
        ));
        assert!(matches!(op(9).op, ParamOp::Transform('Q')));
    }

    #[test]
    fn reads_substitutions() {
        let w = words("echo $(date) `uname` $((1 + 2)) <(ls) ~/x ~root");
        assert!(matches!(w[1].parts[0], WordPart::CommandSub(_)));
        assert!(matches!(w[2].parts[0], WordPart::CommandSub(_)));
        assert!(matches!(w[3].parts[0], WordPart::Arith(_)));
        assert!(matches!(
            w[4].parts[0],
            WordPart::ProcessSub { output: false, .. }
        ));
        assert!(matches!(w[5].parts[0], WordPart::Tilde(ref t) if t.is_empty()));
        assert!(matches!(w[6].parts[0], WordPart::Tilde(ref t) if t == "root"));
    }

    #[test]
    fn reads_extglob_groups() {
        let w = words("echo @(a|b)* !(x)");
        assert_eq!(w[1].static_text().as_deref(), Some("@(a|b)*"));
        assert_eq!(w[2].static_text().as_deref(), Some("!(x)"));
    }

    #[test]
    fn nested_substitution_depth_is_limited() {
        let deep = format!("{}echo{}", "$(".repeat(400), ")".repeat(400));
        assert!(parse(&deep, Dialect::Bash).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
