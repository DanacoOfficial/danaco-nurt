// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::sql_text
// Responsibility:   Lexical reading of SQL text: statement boundaries and the kind of each statement.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Lexical reading of SQL text: statement boundaries and the kind of each
//! statement.
//!
//! The reading follows the tokens of SQLite: a semicolon inside a string
//! literal, a quoted identifier or a comment does not end a statement, and
//! the statements of a trigger body belong to their `CREATE TRIGGER`
//! statement. Identifiers may be quoted with double quotes, backticks or
//! brackets (SQLite grammar rule `nm`).
//!
//! The binder uses [`changes_database`] to decide, before any effect,
//! whether a `sql` call is a change; the `sql` command uses
//! [`statement_kinds`] to run each statement in the right place of its
//! transaction.

/// Words of a statement among which `TRIGGER` marks `CREATE [TEMP] TRIGGER`;
/// only the body of a trigger opens a block with `BEGIN`.
const TRIGGER_KEYWORD_WINDOW: usize = 3;

/// Pragmas that return rows when written as `pragma name(argument)`; every
/// other pragma with an argument or an assignment sets a value.
const QUERY_PRAGMAS: [&str; 10] = [
    "quick_check",
    "table_info",
    "table_xinfo",
    "table_list",
    "index_list",
    "index_info",
    "index_xinfo",
    "foreign_key_list",
    "foreign_key_check",
    "integrity_check",
];

/// Pragmas that change the database or its files even without a value.
const ACTION_PRAGMAS: [&str; 4] = [
    "optimize",
    "shrink_memory",
    "incremental_vacuum",
    "wal_checkpoint",
];

/// Function that loads code into the process.
const EXTENSION_FUNCTION: &str = "load_extension";

/// Kind of one statement of a query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementKind {
    /// `SELECT`, `VALUES`, `EXPLAIN`, a read-only `WITH` and a pragma that
    /// only reads.
    Read,
    /// Any other statement that may change the database, including `SAVEPOINT`,
    /// `RELEASE` and `ROLLBACK TO`.
    Change,
    /// `BEGIN`, with any mode.
    Begin,
    /// `COMMIT` or `END`.
    Commit,
    /// `ROLLBACK` without `TO`.
    Rollback,
    /// `ATTACH`.
    Attach,
    /// `DETACH`.
    Detach,
    /// `VACUUM` without `INTO`.
    Vacuum,
    /// `VACUUM INTO`.
    VacuumInto,
    /// A pragma that sets a value or acts; it runs outside a transaction.
    Pragma,
    /// A statement that calls `load_extension`.
    Extension,
}

/// Number of statements in `query`, counting the statements of trigger
/// bodies as part of their `CREATE TRIGGER` statement.
///
/// # Examples
///
/// ```
/// use nurt_contracts::sql_text::statement_count;
///
/// assert_eq!(statement_count("select 1; select 2;"), 2);
/// assert_eq!(statement_count("select ';'"), 1);
/// ```
/// The example shows the use of `statement_count`.
#[must_use]
pub fn statement_count(query: &str) -> usize {
    statements(query).len()
}

/// Kind of every statement of `query`, in order.
///
/// # Examples
///
/// ```
/// use nurt_contracts::sql_text::{StatementKind, statement_kinds};
///
/// assert_eq!(
///     statement_kinds("begin; select 1; vacuum"),
///     [StatementKind::Begin, StatementKind::Read, StatementKind::Vacuum]
/// );
/// ```
/// The example shows the use of `statement_kinds`.
#[must_use]
pub fn statement_kinds(query: &str) -> Vec<StatementKind> {
    statements(query)
        .iter()
        .map(|statement| kind_of(&statement.tokens))
        .collect()
}

/// Text of every statement of `query`, in order, without the semicolon.
///
/// # Examples
///
/// ```
/// use nurt_contracts::sql_text::statement_texts;
///
/// assert_eq!(statement_texts("select 1; vacuum into 'a';"), ["select 1", "vacuum into 'a'"]);
/// ```
/// The example shows the use of `statement_texts`.
#[must_use]
pub fn statement_texts(query: &str) -> Vec<&str> {
    statements(query)
        .into_iter()
        .map(|statement| statement.text)
        .collect()
}

/// `true` when some statement of `query` may change a database, a
/// connection, a transaction or a file.
///
/// # Examples
///
/// ```
/// use nurt_contracts::sql_text::changes_database;
///
/// assert!(!changes_database("select * from users"));
/// assert!(changes_database("select 1; delete from users"));
/// ```
/// The example shows the use of `changes_database`.
#[must_use]
pub fn changes_database(query: &str) -> bool {
    statement_kinds(query)
        .into_iter()
        .any(|kind| kind != StatementKind::Read)
}

/// One statement of a query: its tokens and its text.
struct Statement<'a> {
    tokens: Vec<Token<'a>>,
    text: &'a str,
}

/// Splits the query into statements.
fn statements(query: &str) -> Vec<Statement<'_>> {
    let mut found = Vec::new();
    let mut current: Vec<Token<'_>> = Vec::new();
    let mut start = 0_usize;
    let mut depth = 0_usize;
    let mut creates = false;
    let mut trigger = false;
    let mut tokens = Tokens::new(query);
    loop {
        tokens.skip_space_and_comments();
        let position = query.len() - tokens.rest.len();
        let Some(token) = tokens.next() else {
            break;
        };
        if token == Token::Symbol(';') {
            if depth == 0 && !current.is_empty() {
                found.push(Statement {
                    tokens: std::mem::take(&mut current),
                    text: query[start..position].trim(),
                });
            }
            continue;
        }
        if current.is_empty() {
            start = position;
            creates = token.is_keyword("CREATE");
            trigger = false;
        }
        if creates && current.len() < TRIGGER_KEYWORD_WINDOW && token.is_keyword("TRIGGER") {
            trigger = true;
        }
        let opens = token.is_keyword("CASE") || (trigger && token.is_keyword("BEGIN"));
        if opens {
            depth += 1;
        } else if token.is_keyword("END") && depth > 0 {
            depth -= 1;
        }
        current.push(token);
    }
    if !current.is_empty() {
        found.push(Statement {
            tokens: current,
            text: query[start..].trim(),
        });
    }
    found
}

/// Returns the kind of the statement.
fn kind_of(tokens: &[Token<'_>]) -> StatementKind {
    if tokens
        .iter()
        .any(|token| token.is_keyword(EXTENSION_FUNCTION))
    {
        return StatementKind::Extension;
    }
    let Some(Token::Word(first)) = tokens.first().copied() else {
        return StatementKind::Change;
    };
    match first.to_ascii_uppercase().as_str() {
        "SELECT" | "VALUES" | "EXPLAIN" => StatementKind::Read,
        "WITH" if with_changes(tokens) => StatementKind::Change,
        "WITH" => StatementKind::Read,
        "PRAGMA" if pragma_changes(tokens.get(1..).unwrap_or_default()) => StatementKind::Pragma,
        "PRAGMA" => StatementKind::Read,
        "BEGIN" => StatementKind::Begin,
        "COMMIT" | "END" => StatementKind::Commit,
        "ROLLBACK" if tokens.iter().any(|token| token.is_keyword("TO")) => StatementKind::Change,
        "ROLLBACK" => StatementKind::Rollback,
        "ATTACH" => StatementKind::Attach,
        "DETACH" => StatementKind::Detach,
        "VACUUM" if tokens.iter().any(|token| token.is_keyword("INTO")) => {
            StatementKind::VacuumInto
        }
        "VACUUM" => StatementKind::Vacuum,
        _ => StatementKind::Change,
    }
}

/// Reports whether the statement makes changes through a with clause.
fn with_changes(tokens: &[Token<'_>]) -> bool {
    tokens.iter().enumerate().any(|(index, token)| {
        token.is_keyword("INSERT")
            || token.is_keyword("UPDATE")
            || token.is_keyword("DELETE")
            || (token.is_keyword("REPLACE")
                && tokens
                    .get(index + 1)
                    .is_some_and(|next| next.is_keyword("INTO")))
    })
}

/// Reports whether the pragma changes the database.
fn pragma_changes(tokens: &[Token<'_>]) -> bool {
    let mut name = None;
    let mut assigned = false;
    let mut called = false;
    for token in tokens {
        match token {
            Token::Word(word) => name = Some(*word),
            Token::Symbol('=') => {
                assigned = true;
                break;
            }
            Token::Symbol('(') => {
                called = true;
                break;
            }
            _ => {}
        }
    }
    let Some(name) = name else {
        return true;
    };
    let listed = |list: &[&str]| list.iter().any(|item| name.eq_ignore_ascii_case(item));
    if assigned {
        true
    } else if called {
        !listed(&QUERY_PRAGMAS)
    } else {
        listed(&ACTION_PRAGMAS)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token<'a> {
    /// Keyword or bare identifier.
    Word(&'a str),
    /// String literal or quoted identifier.
    Quoted,
    /// Any other character outside comments.
    Symbol(char),
}

impl Token<'_> {
    /// Reports whether the token is the keyword.
    fn is_keyword(self, keyword: &str) -> bool {
        matches!(self, Token::Word(word) if word.eq_ignore_ascii_case(keyword))
    }
}

struct Tokens<'a> {
    rest: &'a str,
}

impl<'a> Tokens<'a> {
    /// Creates the tokenizer of the text.
    fn new(sql: &'a str) -> Self {
        Self { rest: sql }
    }

    /// Skips the spaces and comments.
    fn skip_space_and_comments(&mut self) {
        loop {
            let trimmed = self.rest.trim_start();
            if let Some(comment) = trimmed.strip_prefix("--") {
                self.rest = comment.find('\n').map_or("", |end| &comment[end..]);
            } else if let Some(comment) = trimmed.strip_prefix("/*") {
                self.rest = comment.find("*/").map_or("", |end| &comment[end + 2..]);
            } else {
                self.rest = trimmed;
                return;
            }
        }
    }

    /// Skips a quoted run that ends at `close`; a doubled `close` stands for
    /// one character, except in brackets, which have no escape.
    fn skip_quoted(&mut self, close: char, doubled: bool) {
        let mut chars = self.rest.char_indices();
        while let Some((index, character)) = chars.next() {
            if character != close {
                continue;
            }
            let after = index + character.len_utf8();
            if doubled && self.rest[after..].starts_with(close) {
                chars.next();
                continue;
            }
            self.rest = &self.rest[after..];
            return;
        }
        self.rest = "";
    }

    /// Reads a word.
    fn word(&mut self) -> &'a str {
        let end = self
            .rest
            .find(|character: char| !is_word_char(character))
            .unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        word
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    /// Returns the next item.
    fn next(&mut self) -> Option<Self::Item> {
        self.skip_space_and_comments();
        let first = self.rest.chars().next()?;
        if is_word_char(first) {
            return Some(Token::Word(self.word()));
        }
        self.rest = &self.rest[first.len_utf8()..];
        let (close, doubled) = match first {
            '\'' | '"' | '`' => (first, true),
            '[' => (']', false),
            other => return Some(Token::Symbol(other)),
        };
        self.skip_quoted(close, doubled);
        Some(Token::Quoted)
    }
}

/// Reports whether the character belongs to a word.
fn is_word_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$' || !character.is_ascii()
}

#[cfg(test)]
#[path = "tests/sql_text.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
