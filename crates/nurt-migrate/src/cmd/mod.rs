// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-migrate::cmd
// Responsibility:   Translation of one statement of a batch file into a program, with the parser of nurt-cmd.
// Dependencies:     nurt_cmd, nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of one statement of a batch file into a program.
//!
//! The statement is read with the reader and the parser of `nurt-cmd`, the
//! batch-file parser of Nurt; no second parser exists. The tree of the
//! statement is turned into the text of a program in syntax variant A by the
//! rules of [`rules`], and that text is parsed into the tree of the
//! translation. The rules have the identifiers `C01` and up, as the bash
//! rules have `B01` and up and the PowerShell rules `P01` and up.

mod directories;
mod files;
mod location;
mod rules;
mod words;

use nurt_cmd::parse::ast::{Command, CommandKind, Compound, Line, Operator};
use nurt_cmd::parse::{ParseOptions, parse_line};
use nurt_cmd::reader::read_text;
use nurt_contracts::ast::{AstDocument, Program};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::report::{Correction, CorrectionClass};
use nurt_syntax::parse::{ParseOptions as ProgramOptions, Variant, parse};

use crate::translate::Translation;
use words::no_rule;

pub(crate) use location::target as directory_target;

/// Assumption added to a statement that follows `&`.
const SEQUENCE_ASSUMPTION: &str = "the script stops on the first error; cmd runs the command after `&` even when the previous one fails";

/// Program text, rules and assumptions collected while the tree of a
/// statement is translated.
#[derive(Debug, Default)]
pub(super) struct Output {
    lines: Vec<String>,
    rules: Vec<Correction>,
    assumptions: Vec<String>,
}

impl Output {
    /// Adds the text of one statement of the program.
    pub(super) fn line(&mut self, program: String) {
        self.lines.push(program);
    }

    /// Records the application of the rule `rule`, which turned the batch
    /// text `from` into the program text `to`.
    pub(super) fn rule(&mut self, rule: &str, from: &str, to: &str) {
        let id = format!("C{}", self.rules.len().saturating_add(1));
        self.rules.push(Correction {
            id,
            rule: rule.to_owned(),
            class: CorrectionClass::Certain,
            at: None,
            from: from.to_owned(),
            to: to.to_owned(),
            kind: Some("command".to_owned()),
            alternatives: Vec::new(),
        });
    }

    /// Records an assumption of the translation.
    pub(super) fn assume(&mut self, text: String) {
        if !self.assumptions.contains(&text) {
            self.assumptions.push(text);
        }
    }

    /// Parses the collected program text into the translation.
    fn finish(self) -> Result<Translation, Error> {
        let tree = if self.lines.is_empty() {
            AstDocument::new(Program {
                statements: Vec::new(),
            })
        } else {
            parse(
                &self.lines.join("\n"),
                Variant::A,
                &ProgramOptions::default(),
            )
            .map_err(Error::from)?
        };
        Ok(Translation {
            tree,
            rules: self.rules,
            assumptions: self.assumptions,
            records: Vec::new(),
        })
    }
}

/// Translates one statement of a batch file.
///
/// # Errors
///
/// Returns `E_SYNTAX` for text that is not a command, `E_UNCORRECTABLE` for a
/// command without a rule or with an argument that has no equivalent, and
/// `E_PATH_RELATIVE` for a path that depends on the current directory.
pub(crate) fn translate(statement: &str) -> Result<Translation, Error> {
    let command = read_command(statement)?;
    let mut output = Output::default();
    run(&command, &mut output)?;
    output.finish()
}

/// Reads the first logical line of the statement as a command.
fn read_command(statement: &str) -> Result<Command, Error> {
    let script = read_text(statement);
    let text = script
        .lines()
        .iter()
        .map(|line| line.text.trim_start())
        .find(|text| !text.is_empty())
        .unwrap_or_default();
    match parse_line(text, &ParseOptions::default()) {
        Ok(Line::Command(command)) => Ok(command),
        Ok(_) => Err(Error::new(ErrorCode::Uncorrectable, "no translation rule")
            .with_problem("the statement is not a command")),
        Err(error) => Err(Error::new(ErrorCode::Syntax, error.to_string())),
    }
}

/// Translates a command into program text with the rules of the language.
fn run(command: &Command, output: &mut Output) -> Result<(), Error> {
    match &command.kind {
        CommandKind::Simple(simple) => rules::simple(simple, output),
        CommandKind::Compound(compound) => join(compound, output),
        _ => Err(no_rule(
            "a construct of the batch language has no translation rule",
        )),
    }
}

/// Translates two commands joined by an operator into consecutive statements
/// of the program: `&&` and `&` run the second command after the first.
fn join(compound: &Compound, output: &mut Output) -> Result<(), Error> {
    match compound.operator {
        Operator::And => {}
        Operator::Sequence => output.assume(SEQUENCE_ASSUMPTION.to_owned()),
        Operator::Or => {
            return Err(no_rule(
                "an alternative branch (||) has no translation rule",
            ));
        }
        Operator::Pipe => return Err(no_rule("a pipe between commands has no translation rule")),
    }
    run(&compound.left, output)?;
    run(&compound.right, output)
}

#[cfg(test)]
#[path = "../tests/cmd.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
