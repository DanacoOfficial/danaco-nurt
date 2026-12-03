// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::interp::render
// Responsibility:   Text of a command for the display of echo on, and the expansion of the prompt.
// Dependencies:     parse
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The text that echo shows (phase 5).
//!
//! A line at the top level of a batch file is shown as it stands after
//! percent expansion. The commands inside a group `( ... )` are shown one by
//! one when they run, and the tree has no source text, so [`render`] writes
//! a command back from the tree: the name and the arguments as they were
//! kept, the redirections after them, and the keywords of `if` and `for`.
//!
//! The prompt is the value of `PROMPT` (default `$P$G`) with its `$` codes
//! replaced.

use crate::interp::Interpreter;
use crate::interp::redirect;
use crate::parse::ast::{Block, Command, CommandKind, Condition, ForCommand, ForKind, IfCommand};

/// The text of `command` as echo shows it.
pub(super) fn render(command: &Command) -> String {
    let mut text = String::new();
    write_command(command, &mut text);
    text
}

fn write_command(command: &Command, out: &mut String) {
    match &command.kind {
        CommandKind::Simple(simple) => {
            out.push_str(&simple.name);
            out.push_str(&simple.arguments);
            out.push_str(&redirect::describe(&simple.redirections));
        }
        CommandKind::Rem(text) => {
            out.push_str("rem");
            out.push_str(text);
        }
        CommandKind::Block(block) => write_block(block, out),
        CommandKind::If(statement) => write_if(statement, out),
        CommandKind::For(statement) => write_for(statement, out),
        CommandKind::Compound(compound) => {
            write_command(&compound.left, out);
            out.push(' ');
            out.push_str(compound.operator.symbol());
            out.push(' ');
            write_command(&compound.right, out);
        }
    }
}

fn write_block(block: &Block, out: &mut String) {
    out.push('(');
    for (index, inner) in block.commands.iter().enumerate() {
        if index > 0 {
            out.push_str(" & ");
        }
        write_command(inner, out);
    }
    out.push(')');
    out.push_str(&redirect::describe(&block.redirections));
}

fn write_if(statement: &IfCommand, out: &mut String) {
    out.push_str("if ");
    if statement.case_insensitive {
        out.push_str("/i ");
    }
    if statement.negated {
        out.push_str("not ");
    }
    write_condition(&statement.condition, out);
    out.push(' ');
    write_command(&statement.then_branch, out);
    if let Some(other) = &statement.else_branch {
        out.push_str(" else ");
        write_command(other, out);
    }
}

fn write_for(statement: &ForCommand, out: &mut String) {
    out.push_str("for ");
    match &statement.kind {
        ForKind::Items => {}
        ForKind::Directories => out.push_str("/d "),
        ForKind::Recursive { root } => {
            out.push_str("/r ");
            push_optional(root.as_deref(), out);
        }
        ForKind::Numeric => out.push_str("/l "),
        ForKind::Lines { options } => {
            out.push_str("/f ");
            push_optional(options.as_deref(), out);
        }
    }
    out.push('%');
    out.push(statement.variable);
    out.push_str(" in (");
    out.push_str(&statement.set);
    out.push_str(") do ");
    write_command(&statement.body, out);
}

/// Appends `text` and a blank when there is a text.
fn push_optional(text: Option<&str>, out: &mut String) {
    if let Some(text) = text {
        out.push_str(text);
        out.push(' ');
    }
}

fn write_condition(condition: &Condition, out: &mut String) {
    match condition {
        Condition::Compare {
            left,
            operator,
            right,
        } => {
            out.push_str(left);
            out.push(' ');
            out.push_str(operator.symbol());
            out.push(' ');
            out.push_str(right);
        }
        Condition::Exist(path) => {
            out.push_str("exist ");
            out.push_str(path);
        }
        Condition::Defined(name) => {
            out.push_str("defined ");
            out.push_str(name);
        }
        Condition::ErrorLevel(level) => {
            out.push_str("errorlevel ");
            out.push_str(level);
        }
        Condition::CmdExtVersion(version) => {
            out.push_str("cmdextversion ");
            out.push_str(version);
        }
    }
}

impl Interpreter {
    /// The prompt shown before a command when echo is on: the value of the
    /// variable `PROMPT`, or `$P$G`, with these codes replaced: `$P` the
    /// current directory, `$G` `>`, `$L` `<`, `$B` `|`, `$Q` `=`, `$S` a
    /// blank, `$_` a line break, `$$` `$` and `$N` the drive. Other codes are
    /// removed.
    pub(crate) fn prompt_text(&self) -> String {
        let template = self.env.get("PROMPT").unwrap_or("$P$G");
        let directory = std::env::current_dir()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut out = String::new();
        let mut chars = template.chars();
        while let Some(c) = chars.next() {
            if c != '$' {
                out.push(c);
                continue;
            }
            match chars.next().map(|code| code.to_ascii_uppercase()) {
                Some('P') => out.push_str(&directory),
                Some('G') => out.push('>'),
                Some('L') => out.push('<'),
                Some('B') => out.push('|'),
                Some('Q') => out.push('='),
                Some('S') => out.push(' '),
                Some('_') => out.push_str("\r\n"),
                Some('$') => out.push('$'),
                Some('N') if directory.chars().nth(1) == Some(':') => {
                    out.extend(directory.chars().take(2));
                }
                _ => {}
            }
        }
        out
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
