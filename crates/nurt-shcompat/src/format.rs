// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::format
// Responsibility:   Listing of a function the way `declare -f` and `type` of bash print it.
// Dependencies:     ast, ansic
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Listing of a function the way `declare -f` and `type` of bash print it.
//!
//! Bash does not keep the text of a function: it prints the syntax tree again.
//! Words come out as they were written, redirections in their normal form, and
//! the layout follows the rules of `print_cmd.c`: four spaces of indentation,
//! `;` after every command of an inner list, `do` on a line of its own after
//! `for`, and so on.

use crate::ast::{
    AndOrOp, AssignValue, Assignment, CaseEnd, Command, Compound, CompoundCommand, CondExpr, List,
    ListItem, Pipeline, RedirFd, RedirKind, Redirect, SimpleCommand, Word, WordPart,
};

/// Width of one level of indentation.
const STEP: usize = 4;

/// Returns the listing of the function `name` with the body `body`.
pub(crate) fn function_listing(name: &str, body: &Command) -> String {
    let mut printer = Printer::default();
    printer.function(name, body, false);
    printer.out
}

/// Puts text that the printer wrote on several lines on one line, as bash
/// shows a command in the table of jobs.
fn on_one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            while chars.peek() == Some(&' ') {
                chars.next();
            }
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Returns the text of a pipeline in one line, as bash shows it for a job.
pub(crate) fn pipeline_text(pipeline: &Pipeline) -> String {
    let mut printer = Printer::default();
    printer.pipeline(pipeline);
    on_one_line(&printer.out)
}

/// Returns the text of a subshell `( list )` in one line.
pub(crate) fn subshell_text(list: &List) -> String {
    let mut printer = Printer::default();
    printer.out.push_str("( ");
    printer.list(&list.items, false);
    printer.out.push_str(" )");
    on_one_line(&printer.out)
}

#[derive(Default)]
struct Printer {
    out: String,
    indent: usize,
    /// Set after a here-document: the command then needs no `;`.
    heredoc_done: bool,
}

impl Printer {
    /// Starts a new line with the current indentation.
    fn newline(&mut self) {
        self.out.push('\n');
        self.out.push_str(&" ".repeat(self.indent));
    }

    fn function(&mut self, name: &str, body: &Command, nested: bool) {
        if nested {
            self.out.push_str("function ");
        }
        self.out.push_str(name);
        self.out.push_str(" () ");
        self.newline();
        self.out.push_str("{ ");
        self.indent += STEP;
        self.newline();
        match body {
            Command::Compound(compound) if matches!(compound.kind, Compound::Group(_)) => {
                if let Compound::Group(list) = &compound.kind {
                    self.list(&list.items, false);
                }
            }
            other => {
                self.command(other);
            }
        }
        self.indent -= STEP;
        self.newline();
        self.out.push('}');
        if let Command::Compound(compound) = body
            && matches!(compound.kind, Compound::Group(_))
        {
            // Redirections of the body apply at every call of the function.
            self.redirects(&compound.redirects);
        }
    }

    /// Prints the items of a list, each on its own line; `terminate_last` puts
    /// a `;` after the last one.
    fn list(&mut self, items: &[ListItem], terminate_last: bool) {
        let mut previous_background = false;
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                if previous_background {
                    self.out.push(' ');
                } else {
                    self.newline();
                }
            }
            self.heredoc_done = false;
            self.and_or(item);
            let last = index + 1 == items.len();
            if item.background {
                self.out.push_str(" &");
            } else if (!last || terminate_last) && !self.heredoc_done {
                self.out.push(';');
            }
            previous_background = item.background;
        }
    }

    /// Prints the items of a list on one line, as the condition of `if` does.
    fn inline_list(&mut self, list: &List) {
        for (index, item) in list.items.iter().enumerate() {
            if index > 0 {
                self.out.push_str("; ");
            }
            self.and_or(item);
            if item.background {
                self.out.push_str(" &");
            }
        }
    }

    /// Formats the and-or list item.
    fn and_or(&mut self, item: &ListItem) {
        self.pipeline(&item.and_or.first);
        for (operator, pipeline) in &item.and_or.rest {
            self.out.push_str(match operator {
                AndOrOp::And => " && ",
                AndOrOp::Or => " || ",
            });
            self.pipeline(pipeline);
        }
    }

    /// Formats the pipeline.
    fn pipeline(&mut self, pipeline: &Pipeline) {
        if pipeline.timed {
            self.out.push_str(if pipeline.time_posix {
                "time -p "
            } else {
                "time "
            });
        }
        if pipeline.negated {
            self.out.push_str("! ");
        }
        for (index, command) in pipeline.commands.iter().enumerate() {
            if index > 0 {
                self.out.push_str(" | ");
            }
            self.command(command);
            if pipeline.stderr_pipes.get(index).copied().unwrap_or(false) {
                self.out.push_str(" 2>&1");
            }
        }
    }

    /// Formats the command.
    fn command(&mut self, command: &Command) {
        match command {
            Command::Simple(simple) => self.simple(simple),
            Command::Compound(compound) => self.compound(compound),
            Command::Function(definition) => {
                self.function(&definition.name, &definition.body, true);
            }
        }
    }

    /// Formats the simple command with its assignments and redirections.
    fn simple(&mut self, command: &SimpleCommand) {
        let mut parts: Vec<String> = command.assignments.iter().map(assignment_text).collect();
        parts.extend(command.words.iter().map(word_text));
        parts.extend(command.redirects.iter().map(redirect_text));
        self.out.push_str(&parts.join(" "));
        for redirect in &command.redirects {
            if let RedirKind::HereDoc(doc) = &redirect.kind {
                self.out.push('\n');
                self.out.push_str(&doc.raw.borrow());
                self.out.push_str(&doc.delimiter);
                self.out.push('\n');
                self.heredoc_done = true;
            }
        }
    }

    /// Formats the redirections.
    fn redirects(&mut self, redirects: &[Redirect]) {
        for redirect in redirects {
            self.out.push(' ');
            self.out.push_str(&redirect_text(redirect));
        }
    }

    /// Formats the compound command.
    fn compound(&mut self, command: &CompoundCommand) {
        match &command.kind {
            Compound::Group(list) => {
                self.out.push_str("{ ");
                self.indent += STEP;
                self.newline();
                self.list(&list.items, false);
                self.indent -= STEP;
                self.newline();
                self.out.push('}');
            }
            Compound::Subshell(list) => {
                self.out.push_str("( ");
                self.list(&list.items, false);
                self.out.push_str(" )");
            }
            Compound::If(clause) => self.if_clause(clause.branches.as_slice(), &clause.else_body),
            Compound::While {
                until,
                condition,
                body,
            } => {
                self.out.push_str(if *until { "until " } else { "while " });
                self.inline_list(condition);
                self.out.push_str("; do");
                self.loop_body(body, false);
            }
            Compound::For {
                variable,
                words,
                body,
            } => self.for_loop("for", variable, words.as_deref(), body),
            Compound::Select {
                variable,
                words,
                body,
            } => self.for_loop("select", variable, words.as_deref(), body),
            Compound::ArithFor {
                init,
                condition,
                step,
                body,
            } => {
                let section = |word: &Word| word.raw.clone().unwrap_or_default().trim().to_owned();
                self.out.push_str(&format!(
                    "for (({}; {}; {}))",
                    section(init),
                    section(condition),
                    section(step)
                ));
                self.loop_body(body, true);
            }
            Compound::Case { word, clauses } => {
                self.out.push_str(&format!("case {} in ", word_text(word)));
                self.indent += STEP;
                for clause in clauses {
                    self.newline();
                    let patterns: Vec<String> = clause.patterns.iter().map(word_text).collect();
                    self.out.push_str(&patterns.join(" | "));
                    self.out.push(')');
                    if clause.body.items.is_empty() {
                        self.out.push('\n');
                    } else {
                        self.indent += STEP;
                        self.newline();
                        self.list(&clause.body.items, false);
                        self.indent -= STEP;
                    }
                    self.newline();
                    self.out.push_str(match clause.end {
                        CaseEnd::Break => ";;",
                        CaseEnd::FallThrough => ";&",
                        CaseEnd::TestNext => ";;&",
                    });
                }
                self.indent -= STEP;
                self.newline();
                self.out.push_str("esac");
            }
            Compound::Cond(expression) => {
                self.out
                    .push_str(&format!("[[ {} ]]", cond_text(expression)));
            }
            Compound::Arith(word) => {
                let text = word.raw.clone().unwrap_or_default();
                self.out.push_str(&format!("(({text}))"));
            }
            Compound::Coproc { name, body } => {
                self.out.push_str("coproc ");
                if let Some(name) = name {
                    self.out.push_str(name);
                    self.out.push(' ');
                }
                self.command(body);
            }
        }
        self.redirects(&command.redirects);
    }

    /// Formats the if clause with its branches.
    fn if_clause(&mut self, branches: &[(List, List)], else_body: &Option<List>) {
        let Some((condition, body)) = branches.first() else {
            return;
        };
        self.out.push_str("if ");
        self.inline_list(condition);
        self.out.push_str("; then");
        self.indent += STEP;
        self.newline();
        self.list(&body.items, true);
        self.indent -= STEP;
        if branches.len() > 1 || else_body.is_some() {
            self.newline();
            self.out.push_str("else");
            self.indent += STEP;
            self.newline();
            if branches.len() > 1 {
                self.heredoc_done = false;
                self.if_clause(branches.get(1..).unwrap_or_default(), else_body);
                self.out.push(';');
            } else if let Some(rest) = else_body {
                self.list(&rest.items, true);
            }
            self.indent -= STEP;
        }
        self.newline();
        self.out.push_str("fi");
    }

    /// Formats the for loop.
    fn for_loop(&mut self, keyword: &str, variable: &str, words: Option<&[Word]>, body: &List) {
        let listed = match words {
            Some(words) => words.iter().map(word_text).collect::<Vec<_>>().join(" "),
            None => "\"$@\"".to_owned(),
        };
        self.out
            .push_str(&format!("{keyword} {variable} in {listed};"));
        self.loop_body(body, true);
    }

    /// Prints a loop body. With `own_line` the word `do` has a line of its own.
    fn loop_body(&mut self, body: &List, own_line: bool) {
        if own_line {
            self.newline();
            self.out.push_str("do");
        }
        self.indent += STEP;
        self.newline();
        self.list(&body.items, true);
        self.indent -= STEP;
        self.newline();
        self.out.push_str("done");
    }
}

/// Returns the source text of the word.
fn word_text(word: &Word) -> String {
    let has_ansi = word
        .parts
        .iter()
        .any(|part| matches!(part, WordPart::AnsiC(_)));
    if !has_ansi && let Some(raw) = &word.raw {
        return raw.clone();
    }
    let mut text = String::new();
    for part in &word.parts {
        match part {
            WordPart::AnsiC(decoded) if !decoded.contains('\'') => {
                text.push('\'');
                text.push_str(decoded);
                text.push('\'');
            }
            other => text.push_str(&Word::new(vec![other.clone()]).source_text()),
        }
    }
    text
}

/// Returns the source text of the assignment.
fn assignment_text(assignment: &Assignment) -> String {
    let mut text = assignment.name.clone();
    if let Some(index) = &assignment.index {
        text.push('[');
        text.push_str(&word_text(index));
        text.push(']');
    }
    text.push_str(if assignment.append { "+=" } else { "=" });
    match &assignment.value {
        AssignValue::Scalar(word) => text.push_str(&word_text(word)),
        AssignValue::Array(elements) => {
            let items: Vec<String> = elements
                .iter()
                .map(|element| match &element.key {
                    Some(key) => format!("[{}]={}", word_text(key), word_text(&element.value)),
                    None => word_text(&element.value),
                })
                .collect();
            text.push('(');
            text.push_str(&items.join(" "));
            text.push(')');
        }
    }
    text
}

/// Returns the source text of the redirection.
fn redirect_text(redirect: &Redirect) -> String {
    let prefix = |default: i32, always: bool| -> String {
        match &redirect.fd {
            RedirFd::Variable(name) => format!("{{{name}}}"),
            RedirFd::Number(value) if always || *value != default => value.to_string(),
            RedirFd::Default if always => default.to_string(),
            _ => String::new(),
        }
    };
    match &redirect.kind {
        RedirKind::Input(word) => format!("{}< {}", prefix(0, false), word_text(word)),
        RedirKind::Output(word) => format!("{}> {}", prefix(1, false), word_text(word)),
        RedirKind::Clobber(word) => format!("{}>| {}", prefix(1, false), word_text(word)),
        RedirKind::Append(word) => format!("{}>> {}", prefix(1, false), word_text(word)),
        RedirKind::ReadWrite(word) => format!("{}<> {}", prefix(0, false), word_text(word)),
        RedirKind::DupInput(word) => format!("{}<&{}", prefix(0, true), word_text(word)),
        RedirKind::DupOutput(word) => format!("{}>&{}", prefix(1, true), word_text(word)),
        RedirKind::HereDoc(doc) => {
            let operator = if doc.strip_tabs { "<<-" } else { "<<" };
            format!("{}{operator}{}", prefix(0, false), doc.raw_delimiter)
        }
        RedirKind::HereString(word) => format!("{}<<< {}", prefix(0, false), word_text(word)),
        RedirKind::OutputAndError(word) => format!("&> {}", word_text(word)),
        RedirKind::AppendOutputAndError(word) => format!("&>> {}", word_text(word)),
    }
}

/// Returns the source text of the conditional expression.
fn cond_text(expression: &CondExpr) -> String {
    match expression {
        CondExpr::Unary { op, arg } => format!("{op} {}", word_text(arg)),
        CondExpr::Binary { op, lhs, rhs } => {
            format!("{} {op} {}", word_text(lhs), word_text(rhs))
        }
        CondExpr::Word(word) => word_text(word),
        CondExpr::Not(inner) => format!("! {}", cond_text(inner)),
        CondExpr::And(left, right) => format!("{} && {}", cond_text(left), cond_text(right)),
        CondExpr::Or(left, right) => format!("{} || {}", cond_text(left), cond_text(right)),
        CondExpr::Group(inner) => format!("( {} )", cond_text(inner)),
    }
}

#[cfg(test)]
mod tests {
    use super::function_listing;
    use crate::ast::Command;
    use crate::dialect::Dialect;
    use crate::parser::parse;

    /// Formats the source and returns the listing for the tests.
    fn listing(source: &str, name: &str) -> String {
        let program = parse(source, Dialect::Bash).unwrap();
        match &program.items[0].and_or.first.commands[0] {
            Command::Function(definition) => function_listing(name, &definition.body),
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Covers the case: lists a group with semicolons between commands.
    #[test]
    fn lists_a_group_with_semicolons_between_commands() {
        assert_eq!(
            listing("f() { echo a; echo   b; }\n", "f"),
            "f () \n{ \n    echo a;\n    echo b\n}"
        );
    }

    /// Covers the case: lists an if with the layout of bash.
    #[test]
    fn lists_an_if_with_the_layout_of_bash() {
        assert_eq!(
            listing("f() { if a; then b; else c; fi; }\n", "f"),
            "f () \n{ \n    if a; then\n        b;\n    else\n        c;\n    fi\n}"
        );
    }

    /// Covers the case: lists redirections in the normal form.
    #[test]
    fn lists_redirections_in_the_normal_form() {
        assert_eq!(
            listing("f() { echo x >&2; cat < in; }\n", "f"),
            "f () \n{ \n    echo x 1>&2;\n    cat < in\n}"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
