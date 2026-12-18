// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::construct
// Responsibility:   Translation of shell conditions, loops, functions and lists with changes into the constructs of the language.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of shell conditions, loops, functions and lists with
//! changes into the constructs of the language (`when`, `each`, `while`,
//! `repeat`, `steps`, `define`, `params`).
//!
//! The simple commands inside a construct are translated by the table of
//! simple commands in script mode; this module only builds the construct
//! around them and prints it as program text of syntax variant A.

use nurt_contracts::ast::{Head, Span, Statement};
use nurt_contracts::error::{Candidate, Error, ErrorCode};

use crate::record::Correction;

use super::compound::{self, Block, CaseArm, Entry, LoopInput, Node, Simple};
use super::lex::{Word, WordPart, lex};
use super::params::{ParamKind, ScriptParam, rewrite_positionals};
use super::session::{self, Session};
use super::syntax::Connector;
use super::table::BashTable;
use super::tree::{is_identifier, print_program, print_text};
use super::{Assumption, Mode, TranslateContext, Translation};

/// Rule of conditions, loops, functions and lists with changes.
const CONSTRUCT_RULE: &str = "B41";

/// Rule of script and function parameters.
const PARAMS_RULE: &str = "B42";

const INDENT: &str = "    ";

/// The command that waits; the end of the body of an `until` loop.
const WAIT_COMMAND: &str = "sle\u{65}p";

const NO_SPAN: Span = Span {
    line: 1,
    column: 1,
    end_line: 1,
    end_column: 1,
};

/// Translated lines and the number of statements that change something.
#[derive(Debug, Default)]
struct Unit {
    lines: Vec<String>,
    changes: usize,
}

impl Unit {
    /// Builds a unit of one line with the number of changes.
    fn single(line: String, changes: usize) -> Self {
        Self {
            lines: vec![line],
            changes,
        }
    }

    /// Appends the lines and the changes of the other unit.
    fn append(&mut self, other: Unit) {
        self.lines.extend(other.lines);
        self.changes += other.changes;
    }
}

/// A condition with the statements that must run before it.
struct Cond {
    prelude: Vec<String>,
    expr: String,
}

/// A function defined earlier in the script.
#[derive(Clone)]
struct Function {
    name: String,
    params: Vec<ScriptParam>,
}

struct Constructs<'t> {
    table: &'t BashTable,
    context: &'t TranslateContext<'t>,
    names: Vec<String>,
    functions: Vec<Function>,
    rules: Vec<Correction>,
    assumptions: Vec<Assumption>,
    params: Vec<ScriptParam>,
    /// Names bound to records, with the field that stands for the name
    /// where a value is expected: `path` for the files of a loop, `value` for
    /// an answer and `text` for a line of a file.
    records: Vec<(String, &'static str)>,
    counter: usize,
    probable: bool,
    effects: bool,
    /// Whether the body of a function is being translated.
    in_function: bool,
}

/// Translates a script that contains compound commands.
pub(crate) fn translate(
    input: &str,
    context: &TranslateContext<'_>,
    table: &BashTable,
) -> Result<Translation, Error> {
    let rewritten = rewrite_positionals(input);
    let session = Session::new(table, context, &rewritten.text);
    let tokens = lex(&rewritten.text).map_err(|error| {
        session.error(
            ErrorCode::Uncorrectable,
            "unsupported_syntax",
            NO_SPAN,
            &[("reason", &error.to_string())],
        )
    })?;
    let block = compound::parse(&tokens).map_err(|error| {
        session.error(
            ErrorCode::Uncorrectable,
            "unsupported_syntax",
            error.span,
            &[("reason", error.message)],
        )
    })?;
    let mut names: Vec<String> = context.lets.to_vec();
    names.extend(rewritten.params.iter().map(|p| p.name.clone()));
    let mut constructs = Constructs {
        table,
        context,
        names,
        functions: context
            .functions
            .iter()
            .map(|signature| Function {
                name: signature.name.clone(),
                params: vec![ScriptParam::placeholder(); signature.params],
            })
            .collect(),
        rules: Vec::new(),
        assumptions: Vec::new(),
        params: rewritten.params,
        records: Vec::new(),
        counter: 0,
        probable: false,
        effects: false,
        in_function: false,
    };
    let unit = constructs.block(&session, &block)?;
    let mut lines = Vec::new();
    if !constructs.params.is_empty() {
        lines.push("params {".to_owned());
        lines.extend(
            constructs
                .params
                .iter()
                .map(|param| format!("{INDENT}{}", param.declaration())),
        );
        lines.push("}".to_owned());
        let notes: Vec<String> = constructs
            .params
            .iter()
            .filter_map(|param| param.note.clone())
            .collect();
        for text in notes {
            constructs.assumptions.push(Assumption {
                rule: PARAMS_RULE.to_owned(),
                text,
            });
        }
    }
    lines.extend(unit.lines);
    let text = lines.join("\n");
    if constructs.probable && constructs.effects && context.mode == Mode::Live {
        let error = session.error(ErrorCode::Ambiguous, "probable_change", NO_SPAN, &[]);
        return Err(error.with_candidate(Candidate {
            rank: 1,
            reference: None,
            program: text,
            why: None,
        }));
    }
    session.record(
        CONSTRUCT_RULE,
        nurt_contracts::report::CorrectionClass::Certain,
        first_span(&block),
        text.lines().next().unwrap_or_default().to_owned(),
        "habit",
    );
    session.construct_translation(text, constructs.rules, constructs.assumptions)
}

/// Returns the span of the first entry of the block.
fn first_span(block: &Block) -> Span {
    block.entries.first().map_or(NO_SPAN, Entry::span)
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

/// Returns the literal text of the word, if it has one.
fn word_text(word: &Word) -> Option<String> {
    word.literal()
}

/// The expression of a variable that the shell sets itself and a condition
/// reads: `$?` is the exit code of the last program run, `$SECONDS` the whole
/// seconds since the program started.
fn shell_variable(name: &str) -> Option<&'static str> {
    match name {
        "?" => Some("exit_code"),
        "SECONDS" => Some("to_int(elapsed() / 1s)"),
        _ => None,
    }
}

/// Returns the first word of the command as text.
fn first_word(simple: &Simple) -> String {
    simple.words.first().and_then(word_text).unwrap_or_default()
}

mod control_flow;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
