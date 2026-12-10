// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::exec
// Responsibility:   Execution of statements, loops, errors handling and streaming pipelines.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution of statements.
//!
//! Statements write their output to a [`Sink`]. A pipeline of several
//! commands is run as a chain of stages: every stage gets `begin`, then its
//! `process` once per object pushed by the stage before it, then `end`, so
//! objects flow one at a time and nothing is collected unless a command asks
//! for it. A stage that has all it needs stops the stages before it.

use std::sync::Arc;

use nurt_ps_syntax::ast::{
    BreakStatementAst, CatchClauseAst, ChainOperator, CommandBaseAst, ContinueStatementAst,
    DoUntilStatementAst, DoWhileStatementAst, ExpressionAst, ForEachStatementAst, ForStatementAst,
    FunctionDefinitionAst, IfStatementAst, ParamBlockAst, PipelineAst, PipelineBaseAst,
    StatementAst, StatementBlockAst, SwitchStatementAst, ThrowStatementAst, TrapStatementAst,
    TryStatementAst, UnaryOperator, WhileStatementAst,
};

use crate::convert::int_of;
use crate::error::{ErrorCategory, RuntimeError};
use crate::errors::error_of_value;
use crate::interp::{Collect, Discard, Flow, Interp, R, STOP_TYPE, Sink, rt_err};
use crate::lang_types::exception_is_a;
use crate::value::{ScriptBlockValue, Value, fold_case};

/// A stage of a pipeline.
pub(crate) trait StageRun {
    /// The `begin` phase.
    fn begin(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()>;

    /// The `process` phase for one object.
    fn process(&mut self, ip: &mut Interp, item: Value, out: &mut dyn Sink) -> R<()>;

    /// The first stage of a pipeline: produces its objects without input.
    fn source(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()>;

    /// The `end` phase.
    fn end(&mut self, ip: &mut Interp, out: &mut dyn Sink) -> R<()>;

    /// Releases what the stage holds when the pipeline stops early.
    fn abort(&mut self, ip: &mut Interp) {
        let _ = ip;
    }

    /// Whether the stage reads the bytes of the stage before it unchanged.
    fn wants_raw_input(&self) -> bool {
        false
    }

    /// Asks the stage to pass its output on as raw bytes.
    fn set_raw_output(&mut self, raw: bool) {
        let _ = raw;
    }
}

/// The rest of a pipeline seen from the stage before it.
struct Chain<'a> {
    id: u64,
    offset: usize,
    stages: &'a mut [Box<dyn StageRun>],
    tail: &'a mut dyn Sink,
    scope_base: usize,
    frame_base: usize,
    redirect_base: usize,
}

impl Sink for Chain<'_> {
    /// Passes the value on unless the upstream stage was stopped.
    fn emit(&mut self, ip: &mut Interp, value: Value) -> R<()> {
        if let Some(&mark) = ip.stop_marks.get(&self.id)
            && mark >= self.offset
        {
            return Err(Flow::Stop(self.id));
        }
        if ip.shared.stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Flow::Stop(self.id));
        }
        match self.stages.split_first_mut() {
            None => self.tail.emit(ip, value),
            Some((first, rest)) => {
                let saved_scopes = if ip.scopes.len() > self.scope_base {
                    ip.scopes.split_off(self.scope_base)
                } else {
                    Vec::new()
                };
                let saved_frames = if ip.frames.len() > self.frame_base {
                    ip.frames.split_off(self.frame_base)
                } else {
                    Vec::new()
                };
                let saved_redirects = if ip.redirects.len() > self.redirect_base {
                    ip.redirects.split_off(self.redirect_base)
                } else {
                    Vec::new()
                };
                let mut next = Chain {
                    id: self.id,
                    offset: self.offset + 1,
                    stages: rest,
                    tail: &mut *self.tail,
                    scope_base: self.scope_base,
                    frame_base: self.frame_base,
                    redirect_base: self.redirect_base,
                };
                let result = first.process(ip, value, &mut next);
                ip.scopes.truncate(self.scope_base);
                ip.scopes.extend(saved_scopes);
                ip.frames.truncate(self.frame_base);
                ip.frames.extend(saved_frames);
                ip.redirects.truncate(self.redirect_base);
                ip.redirects.extend(saved_redirects);
                result
            }
        }
    }
}

/// Loop control decided from a [`Flow`].
enum LoopAction {
    Next,
    Leave,
    Pass(Flow),
}

/// Returns the action of the loop for the flow and the label.
fn loop_action(flow: Flow, label: Option<&str>) -> LoopAction {
    match flow {
        Flow::Break(None) => LoopAction::Leave,
        Flow::Continue(None) => LoopAction::Next,
        Flow::Break(Some(target)) => {
            if label.is_some_and(|l| l.eq_ignore_ascii_case(&target)) {
                LoopAction::Leave
            } else {
                LoopAction::Pass(Flow::Break(Some(target)))
            }
        }
        Flow::Continue(Some(target)) => {
            if label.is_some_and(|l| l.eq_ignore_ascii_case(&target)) {
                LoopAction::Next
            } else {
                LoopAction::Pass(Flow::Continue(Some(target)))
            }
        }
        other => LoopAction::Pass(other),
    }
}

impl Interp {
    /// Runs statements in order.
    pub(crate) fn exec_statements(
        &mut self,
        statements: &[StatementAst],
        sink: &mut dyn Sink,
    ) -> R<()> {
        for statement in statements {
            self.exec_statement(statement, sink)?;
            self.flush_merged(sink)?;
        }
        Ok(())
    }

    /// Runs the statements and traps of a named block.
    pub(crate) fn exec_with_traps(
        &mut self,
        statements: &[StatementAst],
        traps: &[TrapStatementAst],
        sink: &mut dyn Sink,
    ) -> R<()> {
        if traps.is_empty() {
            return self.exec_statements(statements, sink);
        }
        for statement in statements {
            let result = self
                .exec_statement(statement, sink)
                .and_then(|()| self.flush_merged(sink));
            match result {
                Ok(()) => {}
                Err(Flow::Error(error)) => {
                    if !self.run_trap(traps, *error, sink)? {
                        continue;
                    }
                }
                Err(other) => return Err(other),
            }
        }
        Ok(())
    }

    /// Runs the first trap that matches; `Ok(true)` means the error stays
    /// terminating (never returned: it is propagated as an error).
    fn run_trap(
        &mut self,
        traps: &[TrapStatementAst],
        error: RuntimeError,
        sink: &mut dyn Sink,
    ) -> R<bool> {
        for trap in traps {
            let matches = match &trap.trap_type {
                None => true,
                Some(constraint) => {
                    let name = match self.resolve_type(&constraint.type_name) {
                        Ok(ty) => ty.full_name().to_owned(),
                        Err(_) => constraint.type_name.full_name(),
                    };
                    exception_is_a(&error.exception_type, &name) || name == "System.Exception"
                }
            };
            if !matches {
                continue;
            }
            let record = self.record_error(&error, None);
            self.set_plain("_", record);
            return match self.exec_block(&trap.body, sink) {
                Ok(()) => {
                    self.report_error(error, None)?;
                    Ok(false)
                }
                Err(Flow::Continue(None)) => Ok(false),
                Err(Flow::Break(None)) => Err(Flow::Error(Box::new(error))),
                Err(other) => Err(other),
            };
        }
        Err(Flow::Error(Box::new(error)))
    }

    /// Runs a block of statements, with its traps.
    pub(crate) fn exec_block(&mut self, block: &StatementBlockAst, sink: &mut dyn Sink) -> R<()> {
        self.exec_with_traps(&block.statements, &block.traps, sink)
    }

    /// Runs one statement.
    pub(crate) fn exec_statement(
        &mut self,
        statement: &StatementAst,
        sink: &mut dyn Sink,
    ) -> R<()> {
        self.frame_mut().span = statement.span();
        if self.shared.stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Flow::Stop(0));
        }
        match statement {
            StatementAst::Pipeline(base) => self.exec_pipeline_base(base, sink),
            StatementAst::If(node) => self.exec_if(node, sink),
            StatementAst::Switch(node) => self.exec_switch(node, sink),
            StatementAst::For(node) => self.exec_for(node, sink),
            StatementAst::ForEach(node) => self.exec_foreach(node, sink),
            StatementAst::While(node) => self.exec_while(node, sink),
            StatementAst::DoWhile(node) => self.exec_do_while(node, sink),
            StatementAst::DoUntil(node) => self.exec_do_until(node, sink),
            StatementAst::Try(node) => self.exec_try(node, sink),
            StatementAst::Trap(_) => Ok(()),
            StatementAst::Break(BreakStatementAst { label, .. }) => {
                let label = self.label_text(label.as_ref())?;
                Err(Flow::Break(label))
            }
            StatementAst::Continue(ContinueStatementAst { label, .. }) => {
                let label = self.label_text(label.as_ref())?;
                Err(Flow::Continue(label))
            }
            StatementAst::Return(node) => {
                if let Some(store) = self.frame().method_return.clone() {
                    if let Some(pipeline) = &node.pipeline {
                        let items = self.collect_pipeline(pipeline)?;
                        store.lock().extend(items);
                    }
                    return Err(Flow::Return);
                }
                if let Some(pipeline) = &node.pipeline {
                    self.exec_pipeline_base(pipeline, sink)?;
                }
                Err(Flow::Return)
            }
            StatementAst::Exit(node) => {
                let code = match &node.pipeline {
                    Some(pipeline) => {
                        let items = self.collect_pipeline(pipeline)?;
                        let value = crate::eval::value_of_output(items);
                        match &value {
                            Value::AutomationNull | Value::Null => 0,
                            other => num_traits::AsPrimitive::<i32>::as_(
                                self.int_value(other).unwrap_or(0),
                            ),
                        }
                    }
                    None => 0,
                };
                Err(Flow::Exit(code))
            }
            StatementAst::Throw(node) => self.exec_throw(node),
            StatementAst::FunctionDefinition(node) => {
                self.define_function_statement(node);
                Ok(())
            }
            StatementAst::TypeDefinition(node) => {
                let result = self.define_type_statement(node);
                self.at_span(node.span, result)
            }
            StatementAst::Using(_) => Ok(()),
            StatementAst::Data(node) => {
                let items = {
                    let mut collect = Collect::default();
                    self.exec_block(&node.body, &mut collect)?;
                    collect.0
                };
                let value = crate::eval::value_of_output(items);
                if let Some(name) = &node.variable {
                    self.set_plain(name, value);
                } else {
                    sink.emit(self, value)?;
                }
                Ok(())
            }
            StatementAst::Block(node) => self.exec_block_statement(node, sink),
            StatementAst::Configuration(node) if node.invocation => {
                self.run_configuration(node, sink)
            }
            StatementAst::Configuration(node) => self.define_configuration(node),
        }
    }

    /// Returns the text of the label.
    fn label_text(&mut self, label: Option<&ExpressionAst>) -> R<Option<String>> {
        match label {
            None => Ok(None),
            Some(expression) => {
                let value = self.eval_expr(expression)?;
                Ok(Some(self.text_of(&value)))
            }
        }
    }

    /// Defines the function of the statement.
    pub(crate) fn define_function_statement(&mut self, node: &FunctionDefinitionAst) {
        let mut ast = (*node.body).clone();
        if ast.param_block.is_none() && !node.parameters.is_empty() {
            ast.param_block = Some(ParamBlockAst {
                span: node.span,
                attributes: Vec::new(),
                parameters: node.parameters.clone(),
            });
        }
        let frame = self.frame();
        let block = Arc::new(ScriptBlockValue {
            ast: Arc::new(ast),
            source: frame.source.clone(),
            file: frame.file.clone(),
            session_state: Some(frame.state),
            is_filter: node.is_filter,
            captured: None,
        });
        self.define_function(&node.name, block, node.is_filter);
    }

    /// Runs a pipeline-like statement.
    pub(crate) fn exec_pipeline_base(
        &mut self,
        base: &PipelineBaseAst,
        sink: &mut dyn Sink,
    ) -> R<()> {
        match base {
            PipelineBaseAst::Pipeline(pipeline) => self.exec_pipeline(pipeline, sink),
            PipelineBaseAst::Chain(chain) => {
                let mut discard_left = Collect::default();
                self.exec_pipeline_base(&chain.lhs_pipeline_chain, &mut discard_left)?;
                for value in discard_left.0 {
                    sink.emit(self, value)?;
                }
                let run_right = match chain.operator {
                    ChainOperator::AndAnd => self.last_ok,
                    ChainOperator::OrOr => !self.last_ok,
                };
                if run_right {
                    self.exec_pipeline(&chain.rhs_pipeline, sink)?;
                }
                Ok(())
            }
            PipelineBaseAst::Assignment(assignment) => {
                self.exec_assignment(assignment)?;
                Ok(())
            }
            PipelineBaseAst::Error(_) => Err(rt_err("The statement could not be parsed.")),
        }
    }

    /// The condition of `if`, `while` and the like.
    fn condition(&mut self, pipeline: &PipelineBaseAst) -> R<bool> {
        let items = self.collect_pipeline(pipeline)?;
        let value = match items.len() {
            0 => Value::Null,
            1 => items.into_iter().next().unwrap_or(Value::Null),
            _ => Value::array(items),
        };
        Ok(self.truth(&value))
    }

    /// Executes the if statement.
    fn exec_if(&mut self, node: &IfStatementAst, sink: &mut dyn Sink) -> R<()> {
        for (condition, body) in &node.clauses {
            if self.condition(condition)? {
                return self.exec_block(body, sink);
            }
        }
        if let Some(body) = &node.else_clause {
            return self.exec_block(body, sink);
        }
        Ok(())
    }

    /// Runs the body of the loop and returns its action.
    fn run_loop_body(
        &mut self,
        body: &StatementBlockAst,
        label: Option<&str>,
        sink: &mut dyn Sink,
    ) -> R<bool> {
        match self.exec_block(body, sink) {
            Ok(()) => Ok(true),
            Err(flow) => match loop_action(flow, label) {
                LoopAction::Next => Ok(true),
                LoopAction::Leave => Ok(false),
                LoopAction::Pass(flow) => Err(flow),
            },
        }
    }

    /// Executes the while statement.
    fn exec_while(&mut self, node: &WhileStatementAst, sink: &mut dyn Sink) -> R<()> {
        while self.condition(&node.condition)? {
            if !self.run_loop_body(&node.body, node.label.as_deref(), sink)? {
                break;
            }
        }
        Ok(())
    }

    /// Executes the do-while statement.
    fn exec_do_while(&mut self, node: &DoWhileStatementAst, sink: &mut dyn Sink) -> R<()> {
        loop {
            if !self.run_loop_body(&node.body, node.label.as_deref(), sink)? {
                break;
            }
            if !self.condition(&node.condition)? {
                break;
            }
        }
        Ok(())
    }

    /// Executes the do-until statement.
    fn exec_do_until(&mut self, node: &DoUntilStatementAst, sink: &mut dyn Sink) -> R<()> {
        loop {
            if !self.run_loop_body(&node.body, node.label.as_deref(), sink)? {
                break;
            }
            if self.condition(&node.condition)? {
                break;
            }
        }
        Ok(())
    }

    /// Executes the for statement.
    fn exec_for(&mut self, node: &ForStatementAst, sink: &mut dyn Sink) -> R<()> {
        if let Some(init) = &node.initializer {
            self.exec_pipeline_base(init, &mut Discard)?;
        }
        loop {
            if let Some(condition) = &node.condition
                && !self.condition(condition)?
            {
                break;
            }
            if !self.run_loop_body(&node.body, node.label.as_deref(), sink)? {
                break;
            }
            if let Some(iterator) = &node.iterator {
                self.exec_pipeline_base(iterator, &mut Discard)?;
            }
        }
        Ok(())
    }

    /// Executes the foreach statement.
    fn exec_foreach(&mut self, node: &ForEachStatementAst, sink: &mut dyn Sink) -> R<()> {
        if node.parallel {
            return self.exec_foreach_parallel(node, sink);
        }
        let items = self.collect_pipeline(&node.condition)?;
        let path = node.variable.variable_path.clone();
        for item in items {
            self.assign_var(&path, item)?;
            if !self.run_loop_body(&node.body, node.label.as_deref(), sink)? {
                break;
            }
        }
        Ok(())
    }

    /// Executes the switch statement.
    fn exec_switch(&mut self, node: &SwitchStatementAst, sink: &mut dyn Sink) -> R<()> {
        let items: Vec<Value> = if node.flags.file {
            let value = {
                let collected = self.collect_pipeline(&node.condition)?;
                crate::eval::value_of_output(collected)
            };
            let path = self.text_of(&value);
            let resolved = self.resolve_fs_path(&path);
            match std::fs::read_to_string(&resolved) {
                Ok(text) => text.lines().map(Value::from).collect(),
                Err(error) => {
                    return Err(Flow::from(
                        RuntimeError::new(
                            "System.IO.FileNotFoundException",
                            format!("Could not read '{}': {error}", resolved.display()),
                        )
                        .with_id("FileReadError"),
                    ));
                }
            }
        } else {
            self.collect_pipeline(&node.condition)?
        };
        let case_sensitive = node.flags.case_sensitive;
        'items: for item in items {
            self.set_plain("_", item.clone());
            let mut matched = false;
            for (test, body) in &node.clauses {
                let hit = self.switch_test(node, test, &item, case_sensitive)?;
                if hit {
                    matched = true;
                    match self.exec_block(body, sink) {
                        Ok(()) => {}
                        Err(Flow::Break(None)) => return Ok(()),
                        Err(Flow::Continue(None)) => continue 'items,
                        Err(flow) => match loop_action(flow, node.label.as_deref()) {
                            LoopAction::Next => continue 'items,
                            LoopAction::Leave => return Ok(()),
                            LoopAction::Pass(flow) => return Err(flow),
                        },
                    }
                }
            }
            if !matched && let Some(body) = &node.default {
                match self.exec_block(body, sink) {
                    Ok(()) => {}
                    Err(Flow::Break(None)) => return Ok(()),
                    Err(Flow::Continue(None)) => continue 'items,
                    Err(flow) => match loop_action(flow, node.label.as_deref()) {
                        LoopAction::Next => continue 'items,
                        LoopAction::Leave => return Ok(()),
                        LoopAction::Pass(flow) => return Err(flow),
                    },
                }
            }
        }
        Ok(())
    }

    /// Returns whether the item passes the test of the switch.
    fn switch_test(
        &mut self,
        node: &SwitchStatementAst,
        test: &ExpressionAst,
        item: &Value,
        case_sensitive: bool,
    ) -> R<bool> {
        if let ExpressionAst::ScriptBlock(block) = test {
            let frame = self.frame();
            let value = Arc::new(ScriptBlockValue {
                ast: block.script_block.clone(),
                source: frame.source.clone(),
                file: frame.file.clone(),
                session_state: Some(frame.state),
                is_filter: false,
                captured: None,
            });
            let output = self.invoke_script_block_values(&value, Some(item.clone()), vec![])?;
            let result = crate::eval::value_of_output(output);
            return Ok(self.truth(&result));
        }
        let expected = self.eval_expr(test)?;
        let flags = node.flags;
        if flags.regex {
            let pattern = self.text_of(&expected);
            let text = self.text_of(item);
            let regex = crate::operators::compile_regex(
                &pattern,
                crate::operators::RegexFlags {
                    ignore_case: !case_sensitive,
                    ..Default::default()
                },
            )?;
            return match regex.captures(&text) {
                Ok(Some(caps)) => {
                    let table = crate::value::PsHashtable::new(false);
                    for (index, name) in regex.capture_names().enumerate() {
                        if let Some(group) = caps.get(index) {
                            let key = match name {
                                Some(name) => Value::from(name),
                                None => Value::Int32(num_traits::AsPrimitive::<i32>::as_(index)),
                            };
                            table.insert(key, Value::from(group.as_str()));
                        }
                    }
                    self.set_plain("matches", Value::Hashtable(table));
                    Ok(true)
                }
                _ => Ok(false),
            };
        }
        if flags.wildcard {
            let pattern = self.text_of(&expected);
            let text = self.text_of(item);
            return Ok(crate::operators::wildcard_match(
                &pattern,
                &text,
                !case_sensitive,
            ));
        }
        if let Value::ScriptBlock(_) = expected {
            return Ok(false);
        }
        Ok(self.values_equal(item, &expected, case_sensitive))
    }

    /// Returns whether the catch clause matches the error.
    fn catch_matches(&mut self, clause: &CatchClauseAst, error: &RuntimeError) -> bool {
        if clause.catch_types.is_empty() {
            return true;
        }
        for constraint in &clause.catch_types {
            let resolved = self.resolve_type(&constraint.type_name);
            let name = match &resolved {
                Ok(ty) => ty.full_name().to_owned(),
                Err(_) => constraint.type_name.full_name(),
            };
            let mut current = Some(error);
            while let Some(candidate) = current {
                if exception_is_a(&candidate.exception_type, &name) {
                    return true;
                }
                current = candidate.inner.as_deref();
            }
            if name == "System.Exception" || name == "System.Object" {
                return true;
            }
            if let (Some(thrown), Ok(ty)) = (&error.thrown, &resolved)
                && ty.is_instance(thrown)
            {
                return true;
            }
        }
        false
    }

    /// Executes the try statement.
    fn exec_try(&mut self, node: &TryStatementAst, sink: &mut dyn Sink) -> R<()> {
        let mut outcome = self.exec_block(&node.body, sink);
        if let Err(Flow::Error(error)) = outcome {
            let error = *error;
            let mut handled = None;
            for clause in &node.catch_clauses {
                if self.catch_matches(clause, &error) {
                    handled = Some(clause);
                    break;
                }
            }
            outcome = match handled {
                Some(clause) => {
                    let record = self.record_error(&error, None);
                    self.set_plain("_", record);
                    // The failed statement leaves `$?` false; an empty
                    // `catch` keeps it so.
                    self.last_ok = false;
                    self.failures += 1;
                    self.exec_block(&clause.body, sink)
                }
                None => Err(Flow::Error(Box::new(error))),
            };
        }
        if let Some(finally) = &node.finally {
            self.exec_block(finally, sink)?;
        }
        outcome
    }

    /// Executes the throw statement.
    fn exec_throw(&mut self, node: &ThrowStatementAst) -> R<()> {
        let value = match &node.pipeline {
            Some(pipeline) => {
                let items = self.collect_pipeline(pipeline)?;
                crate::eval::value_of_output(items)
            }
            None => match self.lookup_var("_") {
                Some(current) if error_of_value(&current).is_some() => current,
                _ => Value::from("ScriptHalted"),
            },
        };
        let mut error = self.error_from_thrown(&value);
        if error.position.is_none() {
            error.position = Some(self.position_at(node.span));
        }
        Err(Flow::Error(Box::new(error)))
    }

    /// The error a `throw` of `value` raises.
    pub(crate) fn error_from_thrown(&mut self, value: &Value) -> RuntimeError {
        if let Some(error) = error_of_value(value) {
            return error;
        }
        if let Value::Instance(instance) = value
            && crate::errors::is_exception_instance(instance)
        {
            let message = match instance.get_property("Message", self) {
                Ok(Some(text)) => self.text_of(&text),
                _ => String::new(),
            };
            let mut error = RuntimeError::new(instance.ps_type().full_name().to_owned(), message);
            error.thrown = Some(value.clone());
            return error;
        }
        let text = match value {
            Value::Null | Value::AutomationNull => "ScriptHalted".to_owned(),
            other => self.text_of(other),
        };
        let mut error = RuntimeError::runtime(text.clone())
            .with_id(text)
            .with_category(ErrorCategory::OperationStopped);
        error.target = Some(value.clone());
        error.thrown = Some(value.clone());
        error
    }

    /// Runs a pipeline.
    pub(crate) fn exec_pipeline(&mut self, pipeline: &PipelineAst, sink: &mut dyn Sink) -> R<()> {
        if pipeline.background {
            return self.start_background_pipeline(pipeline, sink);
        }
        if self.dsc.is_some() && self.try_dsc_keyword(pipeline)? {
            return Ok(());
        }
        let elements = &pipeline.pipeline_elements;
        if let [CommandBaseAst::Expression(element)] = elements.as_slice()
            && element.redirections.is_empty()
        {
            let failures = self.failures;
            let result = self.eval_expr(&element.expression);
            let value = self.at_span(element.span, result)?;
            // `$?` is true after an expression statement in which no command
            // failed; it is read before it is set, so `$?` itself reports the
            // statement before it.
            if self.failures == failures {
                self.last_ok = true;
            }
            if let ExpressionAst::Unary(unary) = &element.expression
                && matches!(
                    unary.operator,
                    UnaryOperator::PlusPlus
                        | UnaryOperator::MinusMinus
                        | UnaryOperator::PostfixPlusPlus
                        | UnaryOperator::PostfixMinusMinus
                )
            {
                return Ok(());
            }
            return self.emit_enumerated(value, sink);
        }
        let id = self.next_id();
        let count = elements.len();
        let mut stages: Vec<Box<dyn StageRun>> = Vec::with_capacity(count);
        for (index, element) in elements.iter().enumerate() {
            self.frame_mut().span = element.span();
            let prepared = self.prepare_stage(element, id, index, index + 1 == count);
            let stage = self.at_span(element.span(), prepared)?;
            stages.push(stage);
        }
        let feeds_raw: Vec<bool> = stages
            .iter()
            .skip(1)
            .map(|next| next.wants_raw_input())
            .collect();
        for (stage, raw) in stages.iter_mut().zip(feeds_raw) {
            if raw {
                stage.set_raw_output(true);
            }
        }
        self.last_ok = true;
        let scope_base = self.scopes.len();
        let frame_base = self.frames.len();
        let redirect_base = self.redirects.len();
        let result = self.run_stages(id, &mut stages, sink, scope_base, frame_base, redirect_base);
        self.stop_marks.remove(&id);
        match result {
            Err(Flow::Stop(stopped)) if stopped == id => Ok(()),
            other => other,
        }
    }

    /// Runs the stages of the pipeline.
    fn run_stages(
        &mut self,
        id: u64,
        stages: &mut [Box<dyn StageRun>],
        sink: &mut dyn Sink,
        scope_base: usize,
        frame_base: usize,
        redirect_base: usize,
    ) -> R<()> {
        let count = stages.len();
        let mut stopped_at: Option<usize> = None;
        for index in 0..count {
            let (head, rest) = stages.split_at_mut(index + 1);
            let mut chain = Chain {
                id,
                offset: index + 1,
                stages: rest,
                tail: &mut *sink,
                scope_base,
                frame_base,
                redirect_base,
            };
            let began = match head.last_mut() {
                Some(stage) => stage.begin(self, &mut chain),
                None => Ok(()),
            };
            match began {
                Ok(()) => {}
                Err(Flow::Stop(stop_id)) if stop_id == id => {
                    stopped_at = Some(index);
                    break;
                }
                Err(other) => {
                    self.abort_stages(stages);
                    return Err(other);
                }
            }
        }
        if stopped_at.is_none() {
            let (head, rest) = stages.split_at_mut(1);
            let mut chain = Chain {
                id,
                offset: 1,
                stages: rest,
                tail: &mut *sink,
                scope_base,
                frame_base,
                redirect_base,
            };
            let sourced = match head.first_mut() {
                Some(stage) => stage.source(self, &mut chain),
                None => Ok(()),
            };
            match sourced {
                Ok(()) => {}
                Err(Flow::Stop(stop_id)) if stop_id == id => {}
                Err(other) => {
                    self.abort_stages(stages);
                    return Err(other);
                }
            }
        }
        let first_end = self.stop_marks.get(&id).copied().unwrap_or(0);
        for index in 0..count {
            if index < first_end {
                if let Some(stage) = stages.get_mut(index) {
                    stage.abort(self);
                }
                continue;
            }
            let (head, rest) = stages.split_at_mut(index + 1);
            let mut chain = Chain {
                id,
                offset: index + 1,
                stages: rest,
                tail: &mut *sink,
                scope_base,
                frame_base,
                redirect_base,
            };
            let ended = match head.last_mut() {
                Some(stage) => stage.end(self, &mut chain),
                None => Ok(()),
            };
            match ended {
                Ok(()) => {}
                Err(Flow::Stop(stop_id)) if stop_id == id => {}
                Err(other) => {
                    self.abort_stages(stages);
                    return Err(other);
                }
            }
        }
        Ok(())
    }

    /// Aborts the stages of the pipeline.
    fn abort_stages(&mut self, stages: &mut [Box<dyn StageRun>]) {
        for stage in stages.iter_mut() {
            stage.abort(self);
        }
    }

    /// Emits the elements of `value` as a pipeline does: arrays and
    /// enumerable objects unroll one level.
    pub(crate) fn emit_enumerated(&mut self, value: Value, sink: &mut dyn Sink) -> R<()> {
        match &value {
            Value::AutomationNull => Ok(()),
            Value::Array(array) => {
                for item in array.to_vec() {
                    sink.emit(self, item)?;
                }
                Ok(())
            }
            Value::Instance(_) | Value::Object(_) => match self.enumerate_value(&value) {
                Some(items) => {
                    for item in items {
                        sink.emit(self, item)?;
                    }
                    Ok(())
                }
                None => sink.emit(self, value),
            },
            _ => sink.emit(self, value),
        }
    }

    /// The error of a stopped pipeline when code returns it as an error.
    pub(crate) fn is_stop(error: &RuntimeError) -> bool {
        error.exception_type == STOP_TYPE
    }

    /// Looks up a switch label etc.; shared helper for name comparison.
    pub(crate) fn same_name(a: &str, b: &str) -> bool {
        fold_case(a) == fold_case(b)
    }

    /// `$_` helper: the integer value of a variable.
    pub(crate) fn var_int(&mut self, name: &str) -> Option<i64> {
        let value = self.lookup_var(name)?;
        int_of(&value).map(num_traits::AsPrimitive::<i64>::as_)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
