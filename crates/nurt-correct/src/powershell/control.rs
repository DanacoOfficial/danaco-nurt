// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::powershell::control
// Responsibility:   Translation of the control statements of PowerShell: if, foreach, for, while, do, switch, try, trap, function, return, exit, dot sourcing, Import-Module and Invoke-Expression.
// Dependencies:     lex, nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of the control statements of PowerShell.
//!
//! The statements between the braces of a control statement are translated
//! one by one with the translation of single statements, so the table of
//! cmdlets is the one source of what a command becomes. This module reads the
//! structure of the script from the tokens and writes the control words of
//! the language around the translated statements:
//!
//! | PowerShell | Nurt |
//! |---|---|
//! | `if (…) { … } elseif (…) { … } else { … }` | `when … { … } otherwise when … { … } otherwise { … }` |
//! | `foreach ($x in …) { … }` | `each … as x { … }` |
//! | `for ($i = 1; $i -le 10; $i += 2) { … }` | `each 1..10 as i step: 2 { … }` |
//! | `while (…) { … }` | `while … { … }` |
//! | `do { … } until (…)`, `do { … } while (…)` | `repeat until: … { … }`, `repeat until: not (…) { … }` |
//! | `switch ($x) { 'a' { … } default { … } }` | `when @x == "a" { … } otherwise { … }` |
//! | `try { … } catch { … } finally { … }` | `try { … } on_error as e { … } finally { … }` |
//! | `trap { … }` | `on_exit { … }` |
//! | `function F($a, $b = 7) { … }` | `define f(a: text, b: int = 7) { … }` |
//! | `return $x`, `exit 3` | `return @x`, `exit 3` |
//! | `. .\lib.ps1`, `Import-Module lib.psm1` | `import "lib.nurt"` |
//! | `Invoke-Expression 'text'`, `iex "text"` | the translation of the text, written out |
//!
//! `Invoke-Expression` with a text that is built at run time is PowerShell
//! text, which the language cannot run; it ends with `E_UNCORRECTABLE` that
//! names `eval`, the command that runs a text of the language.
//!
//! A condition is read from its text: variables, numbers with size
//! multipliers, strings, `Test-Path`, `$LASTEXITCODE`, `$?` and the operators
//! `-eq -ne -gt -ge -lt -le -and -or -not -match -notmatch -in` are
//! translated; a member access, a method call and a command in a condition
//! are not, and end with `E_UNCORRECTABLE` that names the part.

use nurt_contracts::error::{At, Error, ErrorCode};
use nurt_contracts::report::Correction;

use super::lex::{Positions, Token, TokenKind};
use super::{
    Assumption, LetBinding, PowerShellTable, TranslateContext, Translation, translate_with_lets,
};

/// Rule label of the assumptions made by the translation of control
/// statements.
const CONTROL_RULE: &str = "P50";

/// Help topic of corrections.
const HELP_CORRECTIONS: &str = "help corrections";

const INDENT: &str = "    ";

/// Statement of a script, as far as the structure is concerned.
#[derive(Debug, Clone)]
enum Node {
    /// A statement that the translation of single statements reads: the
    /// byte range of its text.
    Simple {
        start: usize,
        end: usize,
    },
    If {
        arms: Vec<(Part, Vec<Node>)>,
        other: Option<Vec<Node>>,
    },
    Foreach {
        var: String,
        source: Part,
        body: Vec<Node>,
    },
    For {
        clauses: Part,
        body: Vec<Node>,
    },
    While {
        cond: Part,
        body: Vec<Node>,
    },
    Do {
        body: Vec<Node>,
        cond: Part,
        until: bool,
    },
    Switch {
        subject: Part,
        arms: Vec<(Part, Vec<Node>)>,
        default: Option<Vec<Node>>,
    },
    Try {
        body: Vec<Node>,
        catch: Option<Vec<Node>>,
        finally: Option<Vec<Node>>,
    },
    Trap {
        body: Vec<Node>,
    },
    Function {
        name: Part,
        params: Option<Part>,
        body: Vec<Node>,
    },
    Return(Option<Part>),
    Exit(Option<Part>),
    Break,
    Continue,
    Source {
        path: Part,
    },
    Invoke(Part),
}

/// A piece of text of the script with its place.
#[derive(Debug, Clone)]
struct Part {
    start: usize,
    end: usize,
}

/// Keywords that start a control statement in every call.
const ALWAYS: [&str; 6] = ["if", "foreach", "for", "switch", "function", "trap"];

/// Keywords that start a control statement in a script only: Nurt has the
/// same word with another form (`while`, `try`, `return`, `exit`, `break`,
/// `continue`), so a single line of Nurt is not taken for PowerShell.
const SCRIPT_ONLY: [&str; 11] = [
    "while",
    "do",
    "try",
    "return",
    "exit",
    "break",
    "continue",
    "import-module",
    ".",
    "invoke-expression",
    "iex",
];

/// Whether a text holds a control statement of PowerShell at the top level.
pub(super) fn applies(tokens: &[Token], script_mode: bool) -> bool {
    let mut depth = 0_usize;
    let mut at_start = true;
    for (index, token) in tokens.iter().enumerate() {
        match &token.kind {
            TokenKind::OpenBrace | TokenKind::OpenParen | TokenKind::SubExprOpen => depth += 1,
            TokenKind::ArrayOpen | TokenKind::HashOpen => depth += 1,
            TokenKind::CloseBrace | TokenKind::CloseParen => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && at_start && starts_control(tokens, index, script_mode) {
            return true;
        }
        at_start = depth == 0
            && matches!(
                token.kind,
                TokenKind::Newline | TokenKind::Semicolon | TokenKind::CloseBrace
            );
    }
    false
}

/// Reports whether the tokens at the index start a control statement.
fn starts_control(tokens: &[Token], index: usize, script_mode: bool) -> bool {
    let Some(TokenKind::Word(word)) = tokens.get(index).map(|token| &token.kind) else {
        return false;
    };
    let word = word.to_ascii_lowercase();
    let next = tokens.get(index + 1).map(|token| &token.kind);
    let always = ALWAYS.contains(&word.as_str());
    let script = SCRIPT_ONLY.contains(&word.as_str());
    if !always && !(script && script_mode) {
        return word == "try" && tokens.iter().any(is_catch);
    }
    match word.as_str() {
        "if" | "foreach" | "for" | "switch" | "while" => next == Some(&TokenKind::OpenParen),
        "do" | "trap" => matches!(next, Some(TokenKind::OpenBrace | TokenKind::TypeName(_))),
        "function" => matches!(next, Some(TokenKind::Word(_))),
        "try" => next == Some(&TokenKind::OpenBrace),
        _ => true,
    }
}

/// Reports whether the token is the catch keyword.
fn is_catch(token: &Token) -> bool {
    matches!(&token.kind, TokenKind::Word(word) if word.eq_ignore_ascii_case("catch"))
}

/// Translates a script that holds control statements.
pub(super) fn translate(
    input: &str,
    context: &TranslateContext<'_>,
    table: &PowerShellTable,
    tokens: &[Token],
    known: &[LetBinding],
) -> Result<Translation, Error> {
    let mut reader = Reader {
        input,
        tokens,
        pos: 0,
        positions: Positions::new(input),
    };
    let nodes = reader.statements(false)?;
    let mut writer = Writer {
        input,
        context,
        table,
        positions: Positions::new(input),
        known: known.to_vec(),
        rules: Vec::new(),
        assumptions: Vec::new(),
        notes: Vec::new(),
        options: nurt_contracts::envelope::RequestOptions::default(),
        in_catch: false,
    };
    let lines = writer.nodes(&nodes)?;
    let text = lines.join("\n");
    let tree = nurt_syntax::parse::parse(
        &text,
        nurt_syntax::parse::Variant::A,
        &nurt_syntax::parse::ParseOptions::default(),
    )
    .map_err(|error| {
        Error::new(
            ErrorCode::InternalCorrection,
            format!("the translated program does not parse: {error}\n{text}"),
        )
    })?;
    let mut rules = writer.rules;
    for (index, rule) in rules.iter_mut().enumerate() {
        rule.id = format!("C{}", index + 1);
    }
    let bindings = writer
        .known
        .into_iter()
        .filter(|binding| !known.iter().any(|before| before.name == binding.name))
        .collect();
    Ok(Translation {
        tree,
        rules,
        assumptions: writer.assumptions,
        alternatives: Vec::new(),
        notes: writer.notes,
        options: writer.options,
        bindings,
    })
}

/// Reads the structure of a script from its tokens.
struct Reader<'a> {
    input: &'a str,
    tokens: &'a [Token],
    pos: usize,
    positions: Positions,
}

impl Reader<'_> {
    /// Returns the current token kind without consuming it.
    fn peek(&self) -> Option<&TokenKind> {
        self.tokens.get(self.pos).map(|token| &token.kind)
    }

    /// Returns the current word as text.
    fn word(&self) -> Option<String> {
        match self.peek() {
            Some(TokenKind::Word(word)) => Some(word.to_ascii_lowercase()),
            _ => None,
        }
    }

    /// Skips the line breaks and the semicolons.
    fn skip_breaks(&mut self) {
        while matches!(self.peek(), Some(TokenKind::Newline | TokenKind::Semicolon)) {
            self.pos += 1;
        }
    }

    /// Skips the newlines.
    fn skip_newlines(&mut self) {
        while matches!(self.peek(), Some(TokenKind::Newline)) {
            self.pos += 1;
        }
    }

    /// Builds the error at the token with the message.
    fn fail(&self, token: Option<&Token>, message: &str) -> Error {
        let (start, end) = token.map_or((self.input.len(), self.input.len()), |token| {
            (token.start, token.end)
        });
        fail_at(self.input, &self.positions, start, end, message)
    }

    /// Statements up to the closing brace of the block they stand in, or to
    /// the end of the text.
    fn statements(&mut self, in_block: bool) -> Result<Vec<Node>, Error> {
        let mut nodes = Vec::new();
        loop {
            self.skip_breaks();
            match self.peek() {
                None if in_block => {
                    return Err(self.fail(self.tokens.last(), "a block without its closing brace"));
                }
                None => return Ok(nodes),
                Some(TokenKind::CloseBrace) => {
                    if in_block {
                        self.pos += 1;
                        return Ok(nodes);
                    }
                    return Err(self.fail(self.tokens.get(self.pos), "a closing brace alone"));
                }
                Some(_) => nodes.push(self.statement()?),
            }
        }
    }

    /// A block: `{ … }`.
    fn block(&mut self) -> Result<Vec<Node>, Error> {
        self.skip_newlines();
        if self.peek() != Some(&TokenKind::OpenBrace) {
            return Err(self.fail(self.tokens.get(self.pos), "a block in braces is missing"));
        }
        self.pos += 1;
        self.statements(true)
    }

    /// Whether a block that starts with `param(...)` stands at the position.
    fn param_block_follows(&self) -> bool {
        let mut index = self.pos;
        let mut next = || {
            while matches!(
                self.tokens.get(index).map(|token| &token.kind),
                Some(TokenKind::Newline)
            ) {
                index += 1;
            }
            let kind = self.tokens.get(index).map(|token| &token.kind);
            index += 1;
            kind
        };
        next() == Some(&TokenKind::OpenBrace)
            && matches!(next(), Some(TokenKind::Word(word)) if word.eq_ignore_ascii_case("param"))
            && next() == Some(&TokenKind::OpenParen)
    }

    /// The text between the parentheses that stand at the position.
    fn parenthesized(&mut self) -> Result<Part, Error> {
        self.skip_newlines();
        if self.peek() != Some(&TokenKind::OpenParen) {
            return Err(self.fail(self.tokens.get(self.pos), "a parenthesis is missing"));
        }
        let open = self.pos;
        let Some(open_end) = self.tokens.get(open).map(|token| token.end) else {
            return Err(self.fail(self.tokens.get(open), "a parenthesis is missing"));
        };
        let mut depth = 0_usize;
        for (index, token) in self.tokens.iter().enumerate().skip(open) {
            match token.kind {
                TokenKind::OpenParen | TokenKind::SubExprOpen | TokenKind::ArrayOpen => depth += 1,
                TokenKind::CloseParen => {
                    depth -= 1;
                    if depth == 0 {
                        self.pos = index + 1;
                        return Ok(Part {
                            start: open_end,
                            end: token.start,
                        });
                    }
                }
                _ => {}
            }
        }
        Err(self.fail(
            self.tokens.get(open),
            "a parenthesis without its closing one",
        ))
    }

    /// The tokens of the rest of the statement, to a line break, a semicolon
    /// or the closing brace of the block, as a part of the text.
    fn rest(&mut self) -> Option<Part> {
        let first = self.pos;
        let mut depth = 0_usize;
        while let Some(kind) = self.peek() {
            match kind {
                TokenKind::OpenBrace
                | TokenKind::OpenParen
                | TokenKind::SubExprOpen
                | TokenKind::ArrayOpen
                | TokenKind::HashOpen => depth += 1,
                TokenKind::CloseParen => depth = depth.saturating_sub(1),
                TokenKind::CloseBrace if depth == 0 => break,
                TokenKind::CloseBrace => depth -= 1,
                TokenKind::Newline | TokenKind::Semicolon if depth == 0 => break,
                _ => {}
            }
            self.pos += 1;
        }
        let head = self.tokens.get(first)?;
        let tail = self.tokens.get(self.pos.checked_sub(1)?)?;
        (self.pos > first).then_some(Part {
            start: head.start,
            end: tail.end,
        })
    }

    /// Parses a statement.
    fn statement(&mut self) -> Result<Node, Error> {
        let Some(word) = self.word() else {
            return self.simple();
        };
        let next = self.tokens.get(self.pos + 1).map(|token| &token.kind);
        match word.as_str() {
            "if" if next == Some(&TokenKind::OpenParen) => self.if_statement(),
            "foreach" if next == Some(&TokenKind::OpenParen) => self.foreach_statement(),
            "for" if next == Some(&TokenKind::OpenParen) => {
                self.pos += 1;
                let clauses = self.parenthesized()?;
                let body = self.block()?;
                Ok(Node::For { clauses, body })
            }
            "while" if next == Some(&TokenKind::OpenParen) => {
                self.pos += 1;
                let cond = self.parenthesized()?;
                let body = self.block()?;
                Ok(Node::While { cond, body })
            }
            "do" if matches!(next, Some(TokenKind::OpenBrace)) => self.do_statement(),
            "switch" if next == Some(&TokenKind::OpenParen) => self.switch_statement(),
            "try" if next == Some(&TokenKind::OpenBrace) => self.try_statement(),
            "trap" => {
                self.pos += 1;
                if matches!(self.peek(), Some(TokenKind::TypeName(_))) {
                    self.pos += 1;
                }
                Ok(Node::Trap {
                    body: self.block()?,
                })
            }
            "function" if matches!(next, Some(TokenKind::Word(_))) => self.function_statement(),
            "return" => {
                self.pos += 1;
                Ok(Node::Return(self.rest()))
            }
            "exit" => {
                self.pos += 1;
                Ok(Node::Exit(self.rest()))
            }
            "break" => {
                self.pos += 1;
                Ok(Node::Break)
            }
            "continue" => {
                self.pos += 1;
                Ok(Node::Continue)
            }
            "import-module" | "." => {
                let keyword = self.tokens.get(self.pos);
                self.pos += 1;
                match self.rest() {
                    Some(path) => Ok(Node::Source { path }),
                    None => Err(self.fail(keyword, "the file to load is missing")),
                }
            }
            "invoke-expression" | "iex" => {
                let keyword = self.tokens.get(self.pos);
                self.pos += 1;
                match self.rest() {
                    Some(value) => Ok(Node::Invoke(value)),
                    None => Err(self.fail(keyword, "the text to run is missing")),
                }
            }
            _ => self.simple(),
        }
    }

    /// Parses a simple statement.
    fn simple(&mut self) -> Result<Node, Error> {
        match self.rest() {
            Some(part) => Ok(Node::Simple {
                start: part.start,
                end: part.end,
            }),
            None => Err(self.fail(self.tokens.get(self.pos), "a statement is missing")),
        }
    }

    /// Parses an if statement.
    fn if_statement(&mut self) -> Result<Node, Error> {
        self.pos += 1;
        let mut arms = Vec::new();
        let cond = self.parenthesized()?;
        arms.push((cond, self.block()?));
        let mut other = None;
        loop {
            let saved = self.pos;
            self.skip_newlines();
            match self.word().as_deref() {
                Some("elseif") => {
                    self.pos += 1;
                    let cond = self.parenthesized()?;
                    arms.push((cond, self.block()?));
                }
                Some("else") => {
                    self.pos += 1;
                    other = Some(self.block()?);
                    break;
                }
                _ => {
                    self.pos = saved;
                    break;
                }
            }
        }
        Ok(Node::If { arms, other })
    }

    /// Parses a foreach or for statement.
    fn foreach_statement(&mut self) -> Result<Node, Error> {
        let keyword = self.tokens.get(self.pos).cloned();
        self.pos += 1;
        let inside = self.parenthesized()?;
        let text = &self.input[inside.start..inside.end];
        let Some((left, right)) = split_keyword(text, "in") else {
            return Err(self.fail(keyword.as_ref(), "`foreach` without `in`"));
        };
        let var = left.trim().trim_start_matches('$').to_ascii_lowercase();
        if var.is_empty() || !var.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Err(self.fail(keyword.as_ref(), "the variable of `foreach` is not a name"));
        }
        let offset = inside.start + text.len() - right.len();
        let source = Part {
            start: offset,
            end: inside.end,
        };
        let body = self.block()?;
        Ok(Node::Foreach { var, source, body })
    }

    /// Parses a do statement.
    fn do_statement(&mut self) -> Result<Node, Error> {
        self.pos += 1;
        let body = self.block()?;
        self.skip_newlines();
        let until = match self.word().as_deref() {
            Some("until") => true,
            Some("while") => false,
            _ => {
                return Err(self.fail(self.tokens.get(self.pos), "`do` without `while` or `until`"));
            }
        };
        self.pos += 1;
        let cond = self.parenthesized()?;
        Ok(Node::Do { body, cond, until })
    }

    /// Parses a switch statement.
    fn switch_statement(&mut self) -> Result<Node, Error> {
        self.pos += 1;
        let subject = self.parenthesized()?;
        self.skip_newlines();
        if self.peek() != Some(&TokenKind::OpenBrace) {
            return Err(self.fail(
                self.tokens.get(self.pos),
                "the cases of `switch` are missing",
            ));
        }
        self.pos += 1;
        let mut arms = Vec::new();
        let mut default = None;
        loop {
            self.skip_breaks();
            match self.peek() {
                None => {
                    return Err(self.fail(self.tokens.last(), "`switch` without its closing brace"));
                }
                Some(TokenKind::CloseBrace) => {
                    self.pos += 1;
                    break;
                }
                Some(_) => {}
            }
            if self.word().as_deref() == Some("default") {
                self.pos += 1;
                default = Some(self.block()?);
                continue;
            }
            let first = self.pos;
            while !matches!(self.peek(), Some(TokenKind::OpenBrace) | None) {
                self.pos += 1;
            }
            if self.pos == first {
                return Err(self.fail(self.tokens.get(self.pos), "a case of `switch` has no label"));
            }
            let (Some(head), Some(tail)) = (self.tokens.get(first), self.tokens.get(self.pos - 1))
            else {
                return Err(self.fail(self.tokens.get(self.pos), "a case of `switch` has no label"));
            };
            let label = Part {
                start: head.start,
                end: tail.end,
            };
            arms.push((label, self.block()?));
        }
        Ok(Node::Switch {
            subject,
            arms,
            default,
        })
    }

    /// Parses a try statement.
    fn try_statement(&mut self) -> Result<Node, Error> {
        self.pos += 1;
        let body = self.block()?;
        let mut catch = None;
        let mut finally = None;
        loop {
            let saved = self.pos;
            self.skip_newlines();
            match self.word().as_deref() {
                Some("catch") => {
                    if catch.is_some() {
                        return Err(self.fail(
                            self.tokens.get(self.pos),
                            "a second `catch`; the handler of the language takes every error",
                        ));
                    }
                    self.pos += 1;
                    while matches!(self.peek(), Some(TokenKind::TypeName(_) | TokenKind::Comma)) {
                        self.pos += 1;
                    }
                    catch = Some(self.block()?);
                }
                Some("finally") => {
                    self.pos += 1;
                    finally = Some(self.block()?);
                }
                _ => {
                    self.pos = saved;
                    break;
                }
            }
        }
        if catch.is_none() && finally.is_none() {
            return Err(self.fail(
                self.tokens.get(self.pos),
                "`try` without `catch` or `finally`",
            ));
        }
        Ok(Node::Try {
            body,
            catch,
            finally,
        })
    }

    /// Parses a function statement.
    fn function_statement(&mut self) -> Result<Node, Error> {
        self.pos += 1;
        let name = self.tokens.get(self.pos).map(|token| Part {
            start: token.start,
            end: token.end,
        });
        self.pos += 1;
        let mut params = if self.peek() == Some(&TokenKind::OpenParen) {
            Some(self.parenthesized()?)
        } else {
            None
        };
        let body = if params.is_none() && self.param_block_follows() {
            // `function F { param($a) ... }`: the declaration opens the body.
            self.skip_newlines();
            self.pos += 1;
            self.skip_newlines();
            self.pos += 1;
            params = Some(self.parenthesized()?);
            self.statements(true)?
        } else {
            self.block()?
        };
        match name {
            Some(name) => Ok(Node::Function { name, params, body }),
            None => Err(self.fail(self.tokens.get(self.pos), "the function has no name")),
        }
    }
}

/// Splits `text` at the first occurrence of the word `keyword` that stands
/// between spaces, case-insensitively.
fn split_keyword<'t>(text: &'t str, keyword: &str) -> Option<(&'t str, &'t str)> {
    let lower = text.to_ascii_lowercase();
    let needle = format!(" {keyword} ");
    let at = lower.find(&needle)?;
    Some((&text[..at], &text[at + needle.len()..]))
}

/// Builds the error for the range of the input.
fn fail_at(input: &str, positions: &Positions, start: usize, end: usize, message: &str) -> Error {
    let (line, column) = positions.at(input, start);
    let found = input.get(start..end).unwrap_or_default();
    let length = u32::try_from(found.chars().count()).unwrap_or(u32::MAX);
    Error::new(
        ErrorCode::Uncorrectable,
        format!("the PowerShell text has no translation: {message}"),
    )
    .with_at(At::new(line, column, length))
    .with_found(found)
    .with_help(HELP_CORRECTIONS)
}

/// Writes the Nurt program of the structure that the reader found.
struct Writer<'a> {
    input: &'a str,
    context: &'a TranslateContext<'a>,
    table: &'a PowerShellTable,
    positions: Positions,
    known: Vec<LetBinding>,
    rules: Vec<Correction>,
    assumptions: Vec<Assumption>,
    notes: Vec<Assumption>,
    options: nurt_contracts::envelope::RequestOptions,
    /// The statements written are in the handler of a `catch`.
    in_catch: bool,
}

impl Writer<'_> {
    /// Returns the text of the part.
    fn text(&self, part: &Part) -> &str {
        self.input.get(part.start..part.end).unwrap_or_default()
    }

    /// Builds the error at the part with the message.
    fn fail(&self, part: &Part, message: &str) -> Error {
        fail_at(self.input, &self.positions, part.start, part.end, message)
    }

    /// Records an assumption of the translation.
    fn assume(&mut self, text: &str) {
        self.assumptions.push(Assumption {
            rule: CONTROL_RULE.to_owned(),
            text: text.to_owned(),
        });
    }

    /// Translates the nodes to lines.
    fn nodes(&mut self, nodes: &[Node]) -> Result<Vec<String>, Error> {
        let mut lines = Vec::new();
        for node in nodes {
            lines.extend(self.node(node)?);
        }
        Ok(lines)
    }

    /// The lines of a block; an empty block is a statement that does
    /// nothing, as the language has no empty block.
    fn body(&mut self, nodes: &[Node]) -> Result<Vec<String>, Error> {
        let lines = self.nodes(nodes)?;
        if lines.is_empty() {
            self.assume("an empty block is written as `evaluate null`, since a block of the language holds a statement");
            return Ok(vec![format!("{INDENT}evaluate null")]);
        }
        Ok(indent(lines))
    }

    /// Translates the part as a condition.
    fn condition(&self, part: &Part) -> Result<String, Error> {
        expression(self.text(part)).map_err(|reason| self.fail(part, &reason))
    }

    /// Translates a node to lines.
    fn node(&mut self, node: &Node) -> Result<Vec<String>, Error> {
        match node {
            Node::Simple { start, end } => self.simple(*start, *end),
            Node::If { arms, other } => self.if_node(arms, other.as_deref()),
            Node::Foreach { var, source, body } => self.foreach_node(var, source, body),
            Node::For { clauses, body } => self.for_node(clauses, body),
            Node::While { cond, body } => {
                let mut lines = vec![format!("while {} {{", self.condition(cond)?)];
                lines.extend(self.body(body)?);
                lines.push("}".to_owned());
                Ok(lines)
            }
            Node::Do { body, cond, until } => {
                let cond = self.condition(cond)?;
                let head = if *until {
                    format!("repeat until: {cond} {{")
                } else {
                    format!("repeat until: not ({cond}) {{")
                };
                let mut lines = vec![head];
                lines.extend(self.body(body)?);
                lines.push("}".to_owned());
                Ok(lines)
            }
            Node::Switch {
                subject,
                arms,
                default,
            } => self.switch_node(subject, arms, default.as_deref()),
            Node::Try {
                body,
                catch,
                finally,
            } => self.try_node(body, catch.as_deref(), finally.as_deref()),
            Node::Trap { body } => {
                self.assume("`trap` is written as `on_exit`: the handler runs when the program ends, after an error as well");
                let mut lines = vec!["on_exit {".to_owned()];
                lines.extend(self.body(body)?);
                lines.push("}".to_owned());
                Ok(lines)
            }
            Node::Function { name, params, body } => {
                self.function_node(name, params.as_ref(), body)
            }
            Node::Return(value) => Ok(vec![match value {
                Some(part) => format!("return {}", self.condition(part)?),
                None => "return".to_owned(),
            }]),
            Node::Exit(value) => Ok(vec![match value {
                Some(part) => format!("exit {}", self.condition(part)?),
                None => "exit".to_owned(),
            }]),
            Node::Break => Ok(vec!["break".to_owned()]),
            Node::Continue => Ok(vec!["continue".to_owned()]),
            Node::Source { path } => self.source_node(path),
            Node::Invoke(value) => self.invoke_node(value),
        }
    }

    /// Translates a simple command of the range.
    fn simple(&mut self, start: usize, end: usize) -> Result<Vec<String>, Error> {
        let text = self.text(&Part { start, end }).to_owned();
        self.translate_text(text, start, end)
    }

    /// `Invoke-Expression` with a text that is written out is the program
    /// that the text holds; with a text built at run time it has no
    /// translation.
    fn invoke_node(&mut self, part: &Part) -> Result<Vec<String>, Error> {
        let raw = self.text(part).trim().to_owned();
        let Some(text) = plain_literal(&raw) else {
            return Err(self.fail(
                part,
                "the text that `Invoke-Expression` runs is built at run time and is PowerShell text; build a program text of the language and run it with `eval`",
            ));
        };
        self.assume("the text of `Invoke-Expression` is written out, so the program is the translation of that text");
        self.translate_text(text, part.start, part.end)
    }

    /// Translates the text of one statement that stands at `start..end` of
    /// the script.
    fn translate_text(
        &mut self,
        text: String,
        start: usize,
        end: usize,
    ) -> Result<Vec<String>, Error> {
        let part = Part { start, end };
        let mut text = text;
        if self.in_catch {
            text = catch_variable(&text);
        }
        let Some(result) = translate_with_lets(&text, self.context, &self.known, self.table) else {
            return Err(self.fail(&part, "the statement is not a PowerShell command"));
        };
        let translation =
            result.map_err(|error| error_at(error, &self.positions, self.input, start))?;
        let offset = self.input[..start].matches('\n').count();
        for mut rule in translation.rules.clone() {
            if let Some(position) = rule.at.as_mut() {
                position.line = position
                    .line
                    .saturating_add(u32::try_from(offset).unwrap_or(0));
            }
            self.rules.push(rule);
        }
        self.assumptions.extend(translation.assumptions.clone());
        self.notes.extend(translation.notes.clone());
        if !translation.options.is_empty() && self.options.is_empty() {
            self.options = translation.options.clone();
        }
        for binding in &translation.bindings {
            self.bind(binding.clone());
        }
        Ok(translation.text().lines().map(str::to_owned).collect())
    }

    /// Records the binding of a variable.
    fn bind(&mut self, binding: LetBinding) {
        self.known.retain(|known| known.name != binding.name);
        self.known.push(binding);
    }

    /// Translates an if node.
    fn if_node(
        &mut self,
        arms: &[(Part, Vec<Node>)],
        other: Option<&[Node]>,
    ) -> Result<Vec<String>, Error> {
        let mut lines = Vec::new();
        for (index, (cond, body)) in arms.iter().enumerate() {
            let cond = self.condition(cond)?;
            lines.push(if index == 0 {
                format!("when {cond} {{")
            } else {
                format!("}} otherwise when {cond} {{")
            });
            lines.extend(self.body(body)?);
        }
        if let Some(body) = other {
            lines.push("} otherwise {".to_owned());
            lines.extend(self.body(body)?);
        }
        lines.push("}".to_owned());
        Ok(lines)
    }

    /// Translates a foreach node.
    fn foreach_node(
        &mut self,
        var: &str,
        source: &Part,
        body: &[Node],
    ) -> Result<Vec<String>, Error> {
        let (source_text, record) = self.source(source)?;
        self.bind(LetBinding {
            name: var.to_owned(),
            record,
        });
        let body = self.body(body)?;
        let mut lines = vec![format!("each {source_text} as {var} {{")];
        lines.extend(body);
        lines.push("}".to_owned());
        Ok(lines)
    }

    /// The source of a `foreach`: a range, a list, a variable or the records
    /// of a command; with the record type of the records, when they are.
    fn source(&mut self, part: &Part) -> Result<(String, Option<String>), Error> {
        let text = self.text(part).trim().to_owned();
        if let Some((low, high)) = text.split_once("..")
            && let (Ok(low), Ok(high)) = (low.trim().parse::<i64>(), high.trim().parse::<i64>())
        {
            return Ok((format!("{low}..{high}"), None));
        }
        if text.starts_with('$') && text[1..].chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Ok((format!("@{}", text[1..].to_ascii_lowercase()), None));
        }
        if (text.contains(',') && !text.contains(' ')) || text.starts_with("@(") {
            let inner = text.trim_start_matches("@(").trim_end_matches(')');
            let mut items = Vec::new();
            for item in inner.split(',') {
                items.push(expression(item.trim()).map_err(|reason| self.fail(part, &reason))?);
            }
            return Ok((format!("[{}]", items.join(", ")), None));
        }
        let lines = self.simple(part.start, part.end)?;
        let joined = lines.join(" ");
        let record = (joined.starts_with("find ") || joined.starts_with("list "))
            .then(|| "entry".to_owned());
        Ok((format!("({joined})"), record))
    }

    /// Translates a for node.
    fn for_node(&mut self, clauses: &Part, body: &[Node]) -> Result<Vec<String>, Error> {
        let text = self.text(clauses).to_owned();
        let pieces: Vec<&str> = text.split(';').map(str::trim).collect();
        let [init, cond, step] = pieces.as_slice() else {
            return Err(self.fail(clauses, "`for` has three clauses"));
        };
        let unsupported = || {
            self.fail(
                clauses,
                "only `for ($i = A; $i -le B; $i++)` with whole numbers has a translation; write `each A..B as i` by hand",
            )
        };
        let (var, low) = init.split_once('=').ok_or_else(unsupported)?;
        let var = var.trim().trim_start_matches('$').to_ascii_lowercase();
        let low: i64 = low.trim().parse().map_err(|_| unsupported())?;
        let parts: Vec<&str> = cond.split_whitespace().collect();
        let [name, op, bound] = parts.as_slice() else {
            return Err(unsupported());
        };
        if name.trim_start_matches('$').to_ascii_lowercase() != var {
            return Err(unsupported());
        }
        let bound: i64 = bound.parse().map_err(|_| unsupported())?;
        let high = match op.to_ascii_lowercase().as_str() {
            "-le" => bound,
            "-lt" => bound.checked_sub(1).ok_or_else(unsupported)?,
            _ => return Err(unsupported()),
        };
        let step_by = step_of(step, &var).ok_or_else(unsupported)?;
        self.bind(LetBinding {
            name: var.clone(),
            record: None,
        });
        let head = if step_by == 1 {
            format!("each {low}..{high} as {var} {{")
        } else {
            format!("each {low}..{high} as {var} step: {step_by} {{")
        };
        let mut lines = vec![head];
        lines.extend(self.body(body)?);
        lines.push("}".to_owned());
        Ok(lines)
    }

    /// Translates a switch node.
    fn switch_node(
        &mut self,
        subject: &Part,
        arms: &[(Part, Vec<Node>)],
        default: Option<&[Node]>,
    ) -> Result<Vec<String>, Error> {
        let subject_text = self.condition(subject)?;
        let mut lines = Vec::new();
        for (index, (label, body)) in arms.iter().enumerate() {
            let label = self.condition(label)?;
            lines.push(if index == 0 {
                format!("when {subject_text} == {label} {{")
            } else {
                format!("}} otherwise when {subject_text} == {label} {{")
            });
            lines.extend(self.body(body)?);
        }
        if arms.is_empty() {
            return Err(self.fail(subject, "a `switch` without cases"));
        }
        if let Some(body) = default {
            lines.push("} otherwise {".to_owned());
            lines.extend(self.body(body)?);
        }
        lines.push("}".to_owned());
        self.assume("`switch` compares the subject with each label in turn and runs the first case that is equal, as PowerShell does for text with the same letter case; PowerShell runs every case that matches");
        Ok(lines)
    }

    /// Translates a try node.
    fn try_node(
        &mut self,
        body: &[Node],
        catch: Option<&[Node]>,
        finally: Option<&[Node]>,
    ) -> Result<Vec<String>, Error> {
        let mut lines = vec!["try {".to_owned()];
        lines.extend(self.body(body)?);
        if let Some(handler) = catch {
            lines.push("} on_error as e {".to_owned());
            self.bind(LetBinding {
                name: "e".to_owned(),
                record: None,
            });
            let outer = std::mem::replace(&mut self.in_catch, true);
            let written = self.body(handler);
            self.in_catch = outer;
            lines.extend(written?);
        }
        if let Some(always) = finally {
            lines.push("} finally {".to_owned());
            lines.extend(self.body(always)?);
        }
        lines.push("}".to_owned());
        Ok(lines)
    }

    /// Translates a function node.
    fn function_node(
        &mut self,
        name: &Part,
        params: Option<&Part>,
        body: &[Node],
    ) -> Result<Vec<String>, Error> {
        let written = self.text(name).to_owned();
        let function = written.to_ascii_lowercase().replace('-', "_");
        if function != written {
            self.assume("a function name is written in lower case with `_` for `-`, as the names of the language are");
        }
        let mut declared = Vec::new();
        if let Some(params) = params {
            for item in split_parameters(self.text(params)) {
                declared.push(self.parameter(params, &item)?);
            }
        }
        for (name, _) in &declared {
            self.bind(LetBinding {
                name: name.clone(),
                record: None,
            });
        }
        let signature: Vec<String> = declared.into_iter().map(|(_, text)| text).collect();
        let mut lines = vec![format!("define {function}({}) {{", signature.join(", "))];
        lines.extend(self.body(body)?);
        lines.push("}".to_owned());
        Ok(lines)
    }

    /// One declared parameter of a function: its name and `name: type = default`.
    fn parameter(&self, at: &Part, item: &str) -> Result<(String, String), Error> {
        let (declaration, default) = match item.split_once('=') {
            Some((left, right)) => (left.trim(), Some(right.trim())),
            None => (item.trim(), None),
        };
        let (kind, name) = match declaration.rsplit_once('$') {
            Some((kind, name)) => (
                kind.trim().trim_matches(['[', ']']).to_ascii_lowercase(),
                name,
            ),
            None => return Err(self.fail(at, "a parameter of a function is written `$name`")),
        };
        let name = name.trim().to_ascii_lowercase();
        let default_text = match default {
            Some(text) => Some(expression(text).map_err(|reason| self.fail(at, &reason))?),
            None => None,
        };
        let ty = match kind.as_str() {
            "int" | "int32" | "int64" | "long" => "int",
            "bool" | "switch" => "bool",
            "double" | "float" | "decimal" => "number",
            "string[]" => "list<text>",
            "" => match default_text.as_deref() {
                Some(text) if text.parse::<i64>().is_ok() => "int",
                Some("true" | "false") => "bool",
                _ => "text",
            },
            _ => "text",
        };
        let mut text = format!("{name}: {ty}");
        if let Some(default) = default_text {
            text.push_str(" = ");
            text.push_str(&default);
        }
        Ok((name, text))
    }

    /// Translates a node that sources a script.
    fn source_node(&mut self, path: &Part) -> Result<Vec<String>, Error> {
        let written = self.text(path).trim().trim_matches(['\'', '"']).to_owned();
        let mut file = written.replace('\\', "/");
        for extension in [".ps1", ".psm1"] {
            if file.to_ascii_lowercase().ends_with(extension) {
                file.truncate(file.len() - extension.len());
                file.push_str(".nurt");
            }
        }
        if !file.ends_with(".nurt") {
            return Err(self.fail(
                path,
                "a module is loaded by the path of its `.ps1` or `.psm1` file",
            ));
        }
        self.assume("the library is a Nurt script with the same name and the extension `.nurt`; `nurt migrate` translates the file");
        Ok(vec![format!("import {}", text_literal(&file))])
    }
}

/// Moves the position of an error of a statement to its place in the script.
fn error_at(mut error: Error, positions: &Positions, input: &str, start: usize) -> Error {
    let (line, _) = positions.at(input, start);
    if let Some(at) = error.at.as_mut()
        && let Some(inner) = at.line.as_mut()
    {
        *inner = inner.saturating_add(line.saturating_sub(1));
    }
    error
}

/// The text of a statement of a `catch` with the error variable of the
/// handler of the language: `$_`, `$PSItem` and `$Error[0]` are `$e`, and the
/// message of the exception is `$e.message`.
fn catch_variable(text: &str) -> String {
    let mut out = text.replace("$_.Exception.Message", "$e.message");
    out = out.replace("$PSItem.Exception.Message", "$e.message");
    out = out.replace("$_.Exception", "$e");
    out = out.replace("$PSItem", "$e");
    out.replace("$_", "$e")
}

/// The distance of the loop variable that a step clause adds: `$i++`,
/// `++$i`, `$i += N` and `$i = $i + N`.
fn step_of(clause: &str, var: &str) -> Option<i64> {
    let compact: String = clause
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    let name = format!("${var}");
    if compact == format!("{name}++") || compact == format!("++{name}") {
        return Some(1);
    }
    if let Some(rest) = compact.strip_prefix(&format!("{name}+=")) {
        return rest.parse().ok().filter(|step| *step > 0);
    }
    if let Some(rest) = compact.strip_prefix(&format!("{name}={name}+")) {
        return rest.parse().ok().filter(|step| *step > 0);
    }
    None
}

/// Splits the declaration of the parameters at the commas that stand
/// outside quotes and brackets.
fn split_parameters(text: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut depth = 0_usize;
    for c in text.chars() {
        match (quote, c) {
            (Some(open), c) if c == open => {
                quote = None;
                current.push(c);
            }
            (Some(_), c) => current.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                current.push(c);
            }
            (None, '(' | '[') => {
                depth += 1;
                current.push(c);
            }
            (None, ')' | ']') => {
                depth = depth.saturating_sub(1);
                current.push(c);
            }
            (None, ',') if depth == 0 => items.push(std::mem::take(&mut current)),
            (None, c) => current.push(c),
        }
    }
    if !current.trim().is_empty() {
        items.push(current);
    }
    items
}

/// Indents the lines.
fn indent(lines: Vec<String>) -> Vec<String> {
    lines
        .into_iter()
        .map(|line| {
            if line.is_empty() {
                line
            } else {
                format!("{INDENT}{line}")
            }
        })
        .collect()
}

/// The text of a quoted string that holds no expansion; `None` for any
/// other text.
fn plain_literal(raw: &str) -> Option<String> {
    let chars: Vec<char> = raw.chars().collect();
    let quote = *chars.first()?;
    if (quote != '\'' && quote != '"') || chars.len() < 2 || chars.last() != Some(&quote) {
        return None;
    }
    let inner = chars.get(1..chars.len() - 1)?;
    let mut text = String::new();
    let mut i = 0;
    while let Some(&c) = inner.get(i) {
        if c == quote {
            if inner.get(i + 1) == Some(&quote) {
                text.push(quote);
                i += 2;
                continue;
            }
            return None;
        }
        if quote == '"' && (c == '$' || c == '`') {
            return None;
        }
        text.push(c);
        i += 1;
    }
    Some(text)
}

/// Returns the text as a double quoted literal.
fn text_literal(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Translates the text of a PowerShell expression: a condition, the value of
/// `return` or `exit`, or the text of `Invoke-Expression`.
///
/// # Errors
///
/// The reason that the text has no translation.
fn expression(raw: &str) -> Result<String, String> {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut regex_next = false;
    while let Some(&c) = chars.get(i) {
        if c.is_whitespace() {
            out.push(' ');
            i += 1;
        } else if c == '$' {
            let (text, next) = variable(&chars, i)?;
            out.push_str(&text);
            i = next;
        } else if c == '\'' || c == '"' {
            let (text, next) = string(&chars, i)?;
            if regex_next && c == '\'' {
                out.push_str(&regex_of(&chars, i)?);
            } else {
                out.push_str(&text);
            }
            regex_next = false;
            i = next;
        } else if c == '(' || c == ')' {
            out.push(c);
            i += 1;
        } else if matches!(c, '+' | '*' | '/') {
            out.push(' ');
            out.push(c);
            out.push(' ');
            i += 1;
        } else if c == '!' {
            out.push_str(" not ");
            i += 1;
        } else if c == '-' && chars.get(i + 1).is_some_and(|next| next.is_alphabetic()) {
            let (word, next) = word_at(&chars, i + 1);
            let (op, regex) = operator(&word)?;
            out.push_str(op);
            regex_next = regex;
            i = next;
        } else if c == '-' {
            out.push_str(" - ");
            i += 1;
        } else if c.is_ascii_digit() {
            let (text, next) = number(&chars, i);
            out.push_str(&text);
            i = next;
        } else if c.is_alphabetic() {
            let (word, next) = word_at(&chars, i);
            let (text, after) = bare(&word, &chars, next)?;
            out.push_str(&text);
            i = after;
        } else {
            return Err(format!("`{c}` has no translation in an expression"));
        }
    }
    Ok(out.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The characters from `from` up to `to`, empty for a range outside `chars`.
fn chars_between(chars: &[char], from: usize, to: usize) -> &[char] {
    chars.get(from..to).unwrap_or_default()
}

/// The position of the first character at or after `at` that `keep` rejects.
fn skip_chars(chars: &[char], mut at: usize, keep: impl Fn(char) -> bool) -> usize {
    while chars.get(at).is_some_and(|c| keep(*c)) {
        at += 1;
    }
    at
}

/// Reads a word at the start and returns it with its end.
fn word_at(chars: &[char], start: usize) -> (String, usize) {
    let end = skip_chars(chars, start, |c| {
        c.is_alphanumeric() || matches!(c, '_' | '-')
    });
    (chars_between(chars, start, end).iter().collect(), end)
}

/// The operator `-name` of PowerShell as the word of the language, and
/// whether the next operand is a regular expression.
fn operator(name: &str) -> Result<(&'static str, bool), String> {
    Ok(match name.to_ascii_lowercase().as_str() {
        "eq" | "ieq" | "ceq" => (" == ", false),
        "ne" | "ine" | "cne" => (" != ", false),
        "gt" | "igt" | "cgt" => (" > ", false),
        "ge" | "ige" | "cge" => (" >= ", false),
        "lt" | "ilt" | "clt" => (" < ", false),
        "le" | "ile" | "cle" => (" <= ", false),
        "and" => (" and ", false),
        "or" => (" or ", false),
        "not" => (" not ", false),
        "match" | "imatch" => (" ~ ", true),
        "notmatch" | "inotmatch" => (" !~ ", true),
        "in" => (" in ", false),
        "like" | "notlike" => {
            return Err(
                "`-like` compares with a pattern of wildcards; write the condition with `-match`"
                    .to_owned(),
            );
        }
        other => return Err(format!("the operator `-{other}` has no translation")),
    })
}

/// Reads a variable at the start and returns its name with its end.
fn variable(chars: &[char], start: usize) -> Result<(String, usize), String> {
    let mut end = start + 1;
    let name: String = if chars.get(end) == Some(&'{') {
        let close = chars
            .get(end..)
            .unwrap_or_default()
            .iter()
            .position(|c| *c == '}')
            .ok_or_else(|| "a variable name without its closing brace".to_owned())?;
        let name = chars_between(chars, end + 1, end + close).iter().collect();
        end += close + 1;
        name
    } else {
        let from = end;
        end = skip_chars(chars, end, |c| {
            c.is_alphanumeric() || matches!(c, '_' | ':' | '?')
        });
        if end == from {
            return Err("a `$` without a variable name".to_owned());
        }
        chars_between(chars, from, end).iter().collect()
    };
    if chars.get(end) == Some(&'.') && chars.get(end + 1).is_some_and(|c| c.is_alphabetic()) {
        return Err(format!(
            "a member of `${name}` has no translation; name the value with `let` and read its field"
        ));
    }
    let lower = name.to_ascii_lowercase();
    let text = match lower.as_str() {
        "lastexitcode" => "exit_code".to_owned(),
        "?" => "(exit_code == 0)".to_owned(),
        "true" | "false" | "null" => lower,
        "_" | "psitem" => {
            return Err("`$_` is the variable of a pipeline stage, not of a condition".to_owned());
        }
        _ => match lower.split_once(':') {
            Some(("env", _)) => {
                return Err(
                    "an environment variable is not read in an expression; give it as a parameter"
                        .to_owned(),
                );
            }
            Some((_, rest)) => format!("@{rest}"),
            None => format!("@{lower}"),
        },
    };
    Ok((text, end))
}

/// A quoted string of PowerShell as a text literal; a double-quoted string
/// with variables is a concatenation.
fn string(chars: &[char], start: usize) -> Result<(String, usize), String> {
    let Some(&quote) = chars.get(start) else {
        return Err("a string without its opening quotation mark".to_owned());
    };
    let mut i = start + 1;
    let mut parts: Vec<String> = Vec::new();
    let mut text = String::new();
    while let Some(&c) = chars.get(i) {
        if c == quote {
            if chars.get(i + 1) == Some(&quote) {
                text.push(quote);
                i += 2;
                continue;
            }
            if !text.is_empty() || parts.is_empty() {
                parts.push(text_literal(&text));
            }
            return Ok((parts.join(" + "), i + 1));
        }
        if quote == '"'
            && c == '`'
            && let Some(&escaped) = chars.get(i + 1)
        {
            text.push(match escaped {
                'n' => '\n',
                't' => '\t',
                other => other,
            });
            i += 2;
            continue;
        }
        if quote == '"' && c == '$' {
            if chars.get(i + 1) == Some(&'(') {
                return Err("a subexpression in a string has no translation".to_owned());
            }
            if chars
                .get(i + 1)
                .is_some_and(|next| next.is_alphabetic() || *next == '_')
            {
                let (variable_text, next) = variable_in_string(chars, i)?;
                if !text.is_empty() {
                    parts.push(text_literal(&std::mem::take(&mut text)));
                }
                parts.push(variable_text);
                i = next;
                continue;
            }
        }
        text.push(c);
        i += 1;
    }
    Err("a string without its closing quotation mark".to_owned())
}

/// A variable inside a double-quoted string ends at the first character that
/// is not part of a name, so `"$name.txt"` reads `$name`.
fn variable_in_string(chars: &[char], start: usize) -> Result<(String, usize), String> {
    let end = skip_chars(chars, start + 1, |c| c.is_alphanumeric() || c == '_');
    let name: String = chars_between(chars, start + 1, end).iter().collect();
    let lower = name.to_ascii_lowercase();
    let text = match lower.as_str() {
        "true" | "false" | "null" => lower,
        _ => format!("@{lower}"),
    };
    Ok((text, end))
}

/// The regular expression that a single-quoted operand of `-match` is.
fn regex_of(chars: &[char], start: usize) -> Result<String, String> {
    let mut i = start + 1;
    let mut pattern = String::new();
    while let Some(&current) = chars.get(i) {
        if current == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                pattern.push('\'');
                i += 2;
                continue;
            }
            return Ok(format!("/{}/", pattern.replace('/', "\\/")));
        }
        pattern.push(current);
        i += 1;
    }
    Err("a string without its closing quotation mark".to_owned())
}

/// Reads a number at the start and returns it with its end.
fn number(chars: &[char], start: usize) -> (String, usize) {
    let mut end = start;
    while let Some(&current) = chars.get(end).filter(|c| c.is_ascii_digit() || **c == '.') {
        if current == '.' && chars.get(end + 1) == Some(&'.') {
            break;
        }
        end += 1;
    }
    let digits: String = chars_between(chars, start, end).iter().collect();
    let suffix: String = chars
        .get(end..)
        .unwrap_or_default()
        .iter()
        .take(2)
        .collect::<String>()
        .to_ascii_lowercase();
    let unit = match suffix.as_str() {
        "kb" => Some("kib"),
        "mb" => Some("mib"),
        "gb" => Some("gib"),
        "tb" => Some("tib"),
        _ => None,
    };
    match unit {
        Some(unit) => (format!("{digits}{unit}"), end + 2),
        None => (digits, end),
    }
}

/// A bare word of a condition: `Test-Path` with its path, or `true` and
/// `false`.
fn bare(word: &str, chars: &[char], next: usize) -> Result<(String, usize), String> {
    match word.to_ascii_lowercase().as_str() {
        "test-path" => {
            let i = skip_chars(chars, next, char::is_whitespace);
            if chars.get(i) == Some(&'-') {
                return Err(
                    "`Test-Path` with a parameter other than the path has no translation"
                        .to_owned(),
                );
            }
            let (path, after) = match chars.get(i) {
                Some('$') => variable(chars, i)?,
                Some('\'' | '"') => string(chars, i)?,
                Some(_) => {
                    let end = skip_chars(chars, i, |c| !c.is_whitespace() && c != ')');
                    let written: String = chars_between(chars, i, end).iter().collect();
                    (text_literal(&windows_path(&written)), end)
                }
                None => return Err("`Test-Path` without a path".to_owned()),
            };
            let path = unquote_windows(path);
            Ok((format!("exists({path})"), after))
        }
        "true" | "false" => Ok((word.to_ascii_lowercase(), next)),
        other => Err(format!(
            "`{other}` is a command; a condition holds no command except `Test-Path`"
        )),
    }
}

/// A Windows path in the notation of the language: `C:\x\y` is `C:/x/y`.
fn windows_path(written: &str) -> String {
    let bytes = written.as_bytes();
    let drive = matches!(bytes, [letter, b':', _, ..] if letter.is_ascii_alphabetic());
    if drive {
        let mut path = written.replace('\\', "/");
        path.replace_range(..1, &written[..1].to_ascii_uppercase());
        path
    } else {
        written.replace('\\', "/")
    }
}

/// A path literal that came from a quoted string keeps its quotes; a drive
/// path inside it gets the slashes of the language.
fn unquote_windows(literal: String) -> String {
    match literal
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
    {
        Some(inner) if inner.contains("\\\\") && inner.as_bytes().get(1) == Some(&b':') => {
            let written = inner.replace("\\\\", "\\");
            text_literal(&windows_path(&written))
        }
        _ => literal,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
