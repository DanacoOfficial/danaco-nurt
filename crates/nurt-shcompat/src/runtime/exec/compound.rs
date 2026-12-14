// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::exec::compound
// Responsibility:   Execution of compound commands: groups, conditionals, loops and `case`.
// Dependencies:     expand, shell, sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution of compound commands: groups, conditionals, loops and `case`.

use std::collections::BTreeMap;

use crate::ast::{CaseClause, CaseEnd, Command, Compound, CompoundCommand, IfClause, List, Word};
use crate::expand::{
    arithmetic_prefixed, assign_scalar, expand_pattern, expand_word, expand_words, quote_for_reuse,
};
use crate::flow::{Flow, Interrupt};
use crate::pattern::Pattern;
use crate::runtime::shell::Shell;
use crate::runtime::sys::{self, Fork};
use crate::vars::Value;

/// What a loop does after its body.
enum LoopStep {
    Next,
    Leave,
}

impl Shell {
    /// Runs a compound command with its redirections.
    pub(crate) fn run_compound(&mut self, compound: &CompoundCommand) -> Flow<i32> {
        self.state.line = compound.line;
        let mut undo = Vec::new();
        if !compound.redirects.is_empty() {
            match self.apply_redirects(&compound.redirects, &mut undo) {
                Ok(true) => {}
                Ok(false) => {
                    self.restore_redirects(undo);
                    return Ok(self.redirect_failure_status());
                }
                Err(interrupt) => {
                    self.restore_redirects(undo);
                    return Err(interrupt);
                }
            }
        }
        let mark = self.procsub_fds.len();
        let result = self.run_compound_kind(&compound.kind);
        self.close_process_substitutions_from(mark);
        self.restore_redirects(undo);
        result
    }

    /// Runs the kind of the compound command.
    fn run_compound_kind(&mut self, kind: &Compound) -> Flow<i32> {
        match kind {
            Compound::Group(list) => self.run_list(list),
            Compound::Subshell(list) => self.run_subshell(list),
            Compound::If(clause) => self.run_if(clause),
            Compound::While {
                until,
                condition,
                body,
            } => self.run_while(*until, condition, body),
            Compound::For {
                variable,
                words,
                body,
            }
            | Compound::Select {
                variable,
                words,
                body,
            } => {
                if !crate::vars::is_valid_name(variable) {
                    self.error(&format!("`{variable}': not a valid identifier"));
                    return Ok(1);
                }
                let items = match words {
                    Some(words) => expand_words(self, words)?,
                    None => self.state.positional.clone(),
                };
                if matches!(kind, Compound::Select { .. }) {
                    self.run_select(variable, &items, body)
                } else {
                    self.run_for(variable, items, body)
                }
            }
            Compound::ArithFor {
                init,
                condition,
                step,
                body,
            } => self.run_arith_for(init, condition, step, body),
            Compound::Case { word, clauses } => self.run_case(word, clauses),
            Compound::Cond(expression) => self.eval_cond(expression),
            Compound::Arith(word) => self.run_arith_command(word),
            Compound::Coproc { name, body } => self.run_coproc(name.as_deref(), body),
        }
    }

    /// Runs the list in a subshell.
    fn run_subshell(&mut self, list: &List) -> Flow<i32> {
        match sys::fork() {
            Ok(Fork::Child) => {
                self.enter_subshell();
                let status = self.run_in_child(|shell| shell.run_list(list));
                sys::exit_now(status)
            }
            Ok(Fork::Parent(pid)) => {
                self.wait_foreground(pid, &|| crate::format::subshell_text(list))
            }
            Err(error) => {
                self.error(&format!("fork: {error}"));
                Ok(1)
            }
        }
    }

    /// Runs the condition without triggering the exit on error.
    fn run_condition(&mut self, list: &List) -> Flow<i32> {
        self.suppress_errexit += 1;
        let result = self.run_list(list);
        self.suppress_errexit -= 1;
        result
    }

    /// Runs the if clause.
    fn run_if(&mut self, clause: &IfClause) -> Flow<i32> {
        for (condition, body) in &clause.branches {
            if self.run_condition(condition)? == 0 {
                return self.run_list(body);
            }
        }
        match &clause.else_body {
            Some(body) => self.run_list(body),
            None => Ok(0),
        }
    }

    /// Runs the body of a loop and tells the loop what to do next.
    fn loop_body(&mut self, body: &List, status: &mut i32) -> Flow<LoopStep> {
        self.loop_depth += 1;
        let result = self.run_list(body);
        self.loop_depth -= 1;
        match result {
            Ok(value) => {
                *status = value;
                Ok(LoopStep::Next)
            }
            Err(Interrupt::Break(levels)) => {
                if levels > 1 {
                    Err(Interrupt::Break(levels - 1))
                } else {
                    // `break` itself succeeds, and its status ends the loop.
                    *status = 0;
                    Ok(LoopStep::Leave)
                }
            }
            Err(Interrupt::Continue(levels)) => {
                if levels > 1 {
                    Err(Interrupt::Continue(levels - 1))
                } else {
                    *status = 0;
                    Ok(LoopStep::Next)
                }
            }
            Err(other) => Err(other),
        }
    }

    /// Runs the while or the until loop.
    fn run_while(&mut self, until: bool, condition: &List, body: &List) -> Flow<i32> {
        let mut status = 0;
        loop {
            let tested = self.run_condition(condition)?;
            let go = if until { tested != 0 } else { tested == 0 };
            if !go {
                break;
            }
            if matches!(self.loop_body(body, &mut status)?, LoopStep::Leave) {
                break;
            }
        }
        Ok(status)
    }

    /// Runs the for loop over the items.
    fn run_for(&mut self, variable: &str, items: Vec<String>, body: &List) -> Flow<i32> {
        let mut status = 0;
        let listed = items.join(" ");
        for item in items {
            self.trace_text(&format!("for {variable} in {listed}"));
            if !assign_scalar(self, variable, item, false)? {
                return Ok(1);
            }
            if matches!(self.loop_body(body, &mut status)?, LoopStep::Leave) {
                break;
            }
        }
        Ok(status)
    }

    /// Evaluates the arithmetic word of the for loop.
    fn arith_value(&mut self, word: &Word, prefix: &str) -> Flow<Option<i64>> {
        let text = expand_word(self, word)?;
        if text.trim().is_empty() {
            return Ok(None);
        }
        self.trace_text(&format!("(( {text} ))"));
        Ok(Some(arithmetic_prefixed(self, &text, prefix)?))
    }

    /// Runs the arithmetic for loop.
    fn run_arith_for(
        &mut self,
        init: &Word,
        condition: &Word,
        step: &Word,
        body: &List,
    ) -> Flow<i32> {
        self.arith_value(init, "")?;
        let mut status = 0;
        loop {
            let holds = self
                .arith_value(condition, "")?
                .is_none_or(|value| value != 0);
            if !holds {
                break;
            }
            if matches!(self.loop_body(body, &mut status)?, LoopStep::Leave) {
                break;
            }
            self.arith_value(step, "")?;
        }
        Ok(status)
    }

    /// Runs the arithmetic command.
    fn run_arith_command(&mut self, word: &Word) -> Flow<i32> {
        match self.arith_value(word, "((: ") {
            Ok(Some(value)) => Ok(i32::from(value == 0)),
            Ok(None) => Ok(1),
            Err(Interrupt::Discard(_)) => Ok(1),
            Err(other) => Err(other),
        }
    }

    /// Runs the select loop over the items.
    fn run_select(&mut self, variable: &str, items: &[String], body: &List) -> Flow<i32> {
        let mut status = 0;
        if items.is_empty() {
            return Ok(0);
        }
        let mut show_menu = true;
        loop {
            if show_menu {
                let mut menu = String::new();
                for (index, item) in items.iter().enumerate() {
                    menu.push_str(&format!("{}) {item}\n", index + 1));
                }
                self.err_text(&menu);
            }
            let prompt = self
                .state
                .vars
                .get_scalar("PS3")
                .unwrap_or_else(|| "#? ".to_owned());
            self.err_text(&prompt);
            let Some(line) = read_input_line(0) else {
                // The end of the input ends the prompt line.
                self.err_text("\n");
                break;
            };
            let reply = line.trim_end_matches('\n').to_owned();
            self.state.vars.set_scalar("REPLY", reply.clone()).ok();
            if reply.is_empty() {
                show_menu = true;
                continue;
            }
            show_menu = false;
            let chosen = reply
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|number| *number >= 1)
                .and_then(|number| items.get(number - 1))
                .cloned()
                .unwrap_or_default();
            if !assign_scalar(self, variable, chosen, false)? {
                return Ok(1);
            }
            if matches!(self.loop_body(body, &mut status)?, LoopStep::Leave) {
                break;
            }
        }
        Ok(status)
    }

    /// Returns whether the case clause matches the subject.
    fn case_matches(&mut self, clause: &CaseClause, subject: &str) -> Flow<bool> {
        let nocase = self.state.options.shopt("nocasematch");
        let extglob = self.state.options.shopt("extglob");
        for pattern in &clause.patterns {
            let text = expand_pattern(self, pattern)?;
            if Pattern::parse(&text, extglob, nocase).matches(subject) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Runs the case command.
    fn run_case(&mut self, word: &Word, clauses: &[CaseClause]) -> Flow<i32> {
        let subject = expand_word(self, word)?;
        if self.state.options.xtrace {
            // The trace shows the word as it was written.
            let written = word.raw.clone().unwrap_or_else(|| word.source_text());
            self.trace_text(&format!("case {written} in"));
        }
        let mut status = 0;
        let mut force = false;
        let mut index = 0;
        while let Some(clause) = clauses.get(index) {
            let hit = force || self.case_matches(clause, &subject)?;
            index += 1;
            if !hit {
                continue;
            }
            status = self.run_list(&clause.body)?;
            match clause.end {
                CaseEnd::Break => break,
                CaseEnd::FallThrough => force = true,
                CaseEnd::TestNext => force = false,
            }
        }
        Ok(status)
    }

    /// Runs the coproc command.
    fn run_coproc(&mut self, name: Option<&str>, body: &Command) -> Flow<i32> {
        let name = name.unwrap_or("COPROC").to_owned();
        let (to_child_read, to_child_write) = match sys::pipe() {
            Ok(pair) => pair,
            Err(error) => {
                self.error(&format!("pipe: {error}"));
                return Ok(1);
            }
        };
        let (from_child_read, from_child_write) = match sys::pipe() {
            Ok(pair) => pair,
            Err(error) => {
                sys::close(to_child_read);
                sys::close(to_child_write);
                self.error(&format!("pipe: {error}"));
                return Ok(1);
            }
        };
        match sys::fork() {
            Ok(Fork::Child) => {
                sys::dup2(to_child_read, 0).ok();
                sys::dup2(from_child_write, 1).ok();
                for fd in [
                    to_child_read,
                    to_child_write,
                    from_child_read,
                    from_child_write,
                ] {
                    sys::close(fd);
                }
                self.enter_subshell();
                let status = self.run_in_child(|shell| shell.run_command(body));
                sys::exit_now(status)
            }
            Ok(Fork::Parent(pid)) => {
                sys::close(to_child_read);
                sys::close(from_child_write);
                let mut ends = BTreeMap::new();
                ends.insert(0, from_child_read.to_string());
                ends.insert(1, to_child_write.to_string());
                self.state.vars.set_value(&name, Value::Indexed(ends)).ok();
                self.state
                    .vars
                    .set_scalar(&format!("{name}_PID"), pid.to_string())
                    .ok();
                self.state.background_pid = u32::try_from(pid).ok();
                let text = format!("coproc {}", quote_for_reuse(&name));
                self.jobs.add(pid, vec![pid], text);
                self.coprocess_count += 1;
                Ok(0)
            }
            Err(error) => {
                for fd in [
                    to_child_read,
                    to_child_write,
                    from_child_read,
                    from_child_write,
                ] {
                    sys::close(fd);
                }
                self.error(&format!("fork: {error}"));
                Ok(1)
            }
        }
    }
}

/// Reads a line from a descriptor without buffering, so that the rest of the
/// input stays for other programs. `None` at the end of the input.
/// Reads one line, with its line break, from a descriptor byte by byte, so
/// that nothing after the line is consumed; `None` at the end of the input.
pub(crate) fn read_input_line(fd: i32) -> Option<String> {
    let mut bytes = Vec::new();
    loop {
        match sys::read_byte(fd) {
            Ok(Some(b'\n')) => {
                bytes.push(b'\n');
                break;
            }
            Ok(Some(byte)) => bytes.push(byte),
            Ok(None) | Err(_) => {
                if bytes.is_empty() {
                    return None;
                }
                break;
            }
        }
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
