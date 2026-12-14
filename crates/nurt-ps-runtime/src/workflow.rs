// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::workflow
// Responsibility:   Execution of the workflow statements: parallel, sequence, InlineScript and foreach -Parallel.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Workflow statements.
//!
//! A `workflow` is defined as a function and runs its statements in order.
//! `parallel { }` runs each of its statements on a thread of its own,
//! `sequence { }` runs its statements in order, `InlineScript { }` runs its
//! statements in a scope of their own and `foreach -Parallel` runs the body
//! once per item on up to `-ThrottleLimit` threads. The output of the
//! branches is emitted in the order of the branches, and a variable that a
//! branch assigns at the top level of its block is visible after the
//! statement, as in a workflow.

use std::sync::Arc;

use nurt_ps_syntax::ast::{
    BlockKind, BlockStatementAst, BlockStatementKind, ExpressionAst, ForEachStatementAst,
    NamedBlockAst, PipelineBaseAst, ScriptBlockAst, StatementAst, TrapStatementAst,
};
use nurt_ps_syntax::literal::VariablePath;
use nurt_ps_syntax::position::Span;
use parking_lot::Mutex;

use crate::context::HostStream;
use crate::convert::int_of;
use crate::interp::{Collect, Interp, R, Sink};
use crate::value::{ScriptBlockRef, ScriptBlockValue, Value};

/// Number of threads of `foreach -Parallel` without `-ThrottleLimit`.
const DEFAULT_THROTTLE: usize = 5;

/// One unit of parallel work.
struct Branch {
    /// The statements of the branch.
    block: ScriptBlockRef,
    /// The loop variable and the item bound to it.
    binding: Option<(VariablePath, Value)>,
    /// Variables the branch assigns, copied back after the statement.
    assigned: Vec<String>,
}

/// What a finished branch hands back: its output and the assigned variables.
type Outcome = R<(Vec<Value>, Vec<(String, Value)>)>;

/// The names of the variables assigned by the statements, at the top level.
fn assigned_names(statements: &[StatementAst]) -> Vec<String> {
    let mut names = Vec::new();
    for statement in statements {
        if let StatementAst::Pipeline(PipelineBaseAst::Assignment(node)) = statement
            && let ExpressionAst::Variable(variable) = &node.left
        {
            names.push(variable.variable_path.user_path.clone());
        }
    }
    names
}

impl Interp {
    /// Runs `parallel`, `sequence` or `InlineScript`.
    pub(crate) fn exec_block_statement(
        &mut self,
        node: &BlockStatementAst,
        sink: &mut dyn Sink,
    ) -> R<()> {
        match node.kind {
            BlockStatementKind::Sequence => self.exec_block(&node.body, sink),
            BlockStatementKind::InlineScript => {
                let block =
                    self.statements_block(&node.body.statements, &node.body.traps, node.span);
                self.run_block_simple(&block, None, None, Vec::new(), true, sink)
            }
            BlockStatementKind::Parallel => {
                let branches: Vec<Branch> = node
                    .body
                    .statements
                    .iter()
                    .map(|statement| {
                        let one = std::slice::from_ref(statement);
                        Branch {
                            block: self.statements_block(one, &[], statement.span()),
                            binding: None,
                            assigned: assigned_names(one),
                        }
                    })
                    .collect();
                let width = branches.len();
                self.run_branches(branches, width, sink)
            }
        }
    }

    /// Runs `foreach -Parallel`: the body once per item, on threads.
    pub(crate) fn exec_foreach_parallel(
        &mut self,
        node: &ForEachStatementAst,
        sink: &mut dyn Sink,
    ) -> R<()> {
        let items = self.collect_pipeline(&node.condition)?;
        let throttle = match &node.throttle_limit {
            Some(expression) => {
                let value = self.eval_expr(expression)?;
                int_of(&value)
                    .and_then(|number| usize::try_from(number).ok())
                    .unwrap_or(DEFAULT_THROTTLE)
            }
            None => DEFAULT_THROTTLE,
        };
        let block = self.statements_block(&node.body.statements, &node.body.traps, node.body.span);
        let assigned = assigned_names(&node.body.statements);
        let branches = items
            .into_iter()
            .map(|item| Branch {
                block: block.clone(),
                binding: Some((node.variable.variable_path.clone(), item)),
                assigned: assigned.clone(),
            })
            .collect();
        self.run_branches(branches, throttle, sink)
    }

    /// A script block made of `statements`, bound to the current frame.
    fn statements_block(
        &self,
        statements: &[StatementAst],
        traps: &[TrapStatementAst],
        span: Span,
    ) -> ScriptBlockRef {
        let frame = self.frame();
        let ast = ScriptBlockAst {
            span,
            using_statements: Vec::new(),
            attributes: Vec::new(),
            param_block: None,
            dynamic_param_block: None,
            begin_block: None,
            process_block: None,
            end_block: Some(NamedBlockAst {
                span,
                kind: BlockKind::End,
                unnamed: true,
                statements: statements.to_vec(),
                traps: traps.to_vec(),
            }),
            clean_block: None,
            script_requirements: None,
        };
        Arc::new(ScriptBlockValue {
            ast: Arc::new(ast),
            source: frame.source.clone(),
            file: frame.file.clone(),
            session_state: Some(frame.state),
            is_filter: false,
            captured: None,
        })
    }

    /// Runs the branches on up to `width` threads; emits their output in the
    /// order of the branches and copies the assigned variables back.
    fn run_branches(&mut self, branches: Vec<Branch>, width: usize, sink: &mut dyn Sink) -> R<()> {
        let total = branches.len();
        let results: Arc<Mutex<Vec<Option<Outcome>>>> =
            Arc::new(Mutex::new((0..total).map(|_| None).collect()));
        let logs: Arc<Mutex<Vec<(HostStream, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let queue = Arc::new(Mutex::new(
            branches.into_iter().enumerate().collect::<Vec<_>>(),
        ));
        let forks: Vec<Interp> = (0..width.max(1).min(total))
            .map(|_| self.fork(logs.clone()))
            .collect();
        std::thread::scope(|scope| {
            for mut child in forks {
                let queue = queue.clone();
                let results = results.clone();
                let builder = std::thread::Builder::new().stack_size(64 * 1024 * 1024);
                builder
                    .spawn_scoped(scope, move || {
                        loop {
                            let next = {
                                let mut guard = queue.lock();
                                if guard.is_empty() {
                                    None
                                } else {
                                    Some(guard.remove(0))
                                }
                            };
                            let Some((index, branch)) = next else { break };
                            let outcome = run_branch(&mut child, &branch);
                            if let Some(slot) = results.lock().get_mut(index) {
                                *slot = Some(outcome);
                            }
                        }
                    })
                    .ok();
            }
        });
        for (stream, text) in logs.lock().drain(..) {
            self.host.write(stream, &text);
        }
        let outcomes = std::mem::take(&mut *results.lock());
        for outcome in outcomes.into_iter().flatten() {
            let (output, variables) = outcome?;
            for (name, value) in variables {
                self.set_plain(&name, value);
            }
            for value in output {
                sink.emit(self, value)?;
            }
        }
        Ok(())
    }
}

/// Runs one branch on its own interpreter and reads back the variables it
/// assigned.
fn run_branch(child: &mut Interp, branch: &Branch) -> Outcome {
    if let Some((path, item)) = &branch.binding {
        child.assign_var(path, item.clone())?;
    }
    let mut collect = Collect::default();
    child.run_block_simple(&branch.block, None, None, Vec::new(), false, &mut collect)?;
    let variables = branch
        .assigned
        .iter()
        .filter_map(|name| child.lookup_var(name).map(|value| (name.clone(), value)))
        .collect();
    Ok((collect.0, variables))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
