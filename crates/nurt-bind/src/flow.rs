// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bind::flow
// Responsibility:   Binding of the control constructs: conditions, loops, `steps`, functions and script parameters.
// Dependencies:     nurt_contracts, nurt_correct, nurt_types
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Binding of the control constructs: conditions, loops, `steps`, functions
//! and script parameters.
//!
//! Everything is checked before any effect: conditions are `bool`, loop
//! options have their names and types, names refer to parameters, `let`
//! results or loop variables, functions are called with the declared
//! arguments, and `break` and `continue` stay inside a loop.

use nurt_contracts::ast::{
    Arg, BinOp, Expr, Head, MapEntry, Pipeline, Ref, Span, Stage, Statement, UnOp, is_block_verify,
    verified_script_head,
};
use nurt_contracts::bound::{
    BoundArg, BoundBranch, BoundCall, BoundDefine, BoundEach, BoundExpr, BoundJump, BoundLimit,
    BoundParam, BoundParams, BoundRepeat, BoundStage, BoundStatement, BoundSteps, BoundWhen,
    BoundWhile, Phase,
};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::spec::{ParamType, ScalarType};
use nurt_correct::distance::{EXPECTED_LIMIT, NameEntry, NameIndex, NameKind, expected};

use crate::binder::{Binder, Flow, unsupported};
use crate::cast::Place;
use crate::error::BindError;

/// A function defined earlier in the program.
#[derive(Debug, Clone)]
pub(crate) struct Function {
    pub(crate) name: String,
    pub(crate) params: Vec<BoundParam>,
    /// Whether the body changes the world or runs a program.
    pub(crate) changes: bool,
}

/// Names a construct reads without `@`: the loop variables in scope.
const EXIT_CODE: &str = "exit_code";

/// What is known about the type of a bound condition.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Bool,
    Other(&'static str),
    Unknown,
}

/// Options of a loop after their check.
#[derive(Debug, Default)]
struct LoopOptions {
    parallel: Option<u32>,
    atomic: Option<bool>,
    every_ms: Option<u64>,
    limit: Option<BoundLimit>,
    until: Option<BoundExpr>,
}

fn statement_span(statement: &Statement) -> Option<Span> {
    match statement {
        Statement::Pipeline(pipeline) => pipeline.span,
        _ => None,
    }
}

impl Binder<'_> {
    /// Binds a control construct at the top of a program or in a block.
    pub(crate) fn construct(
        &mut self,
        index: usize,
        statement: &Statement,
    ) -> Result<BoundStatement, BindError> {
        match statement {
            Statement::When(construct) => {
                let mut branches = Vec::with_capacity(construct.branches.len());
                for branch in &construct.branches {
                    let cond = self.condition(&branch.cond)?;
                    let body = self.block(index, &branch.body, &[], false)?;
                    branches.push(BoundBranch {
                        cond,
                        body,
                        span: branch.span,
                    });
                }
                let otherwise = match &construct.otherwise {
                    Some(body) => Some(self.block(index, body, &[], false)?),
                    None => None,
                };
                Ok(BoundStatement::When(BoundWhen {
                    branches,
                    otherwise,
                    span: construct.span,
                }))
            }
            Statement::Each(construct) => {
                let options =
                    self.loop_options("each", &construct.options, &["parallel", "atomic"])?;
                self.last_flow = None;
                let source = self.sequence(&construct.source)?;
                let flow = match &construct.source {
                    Expr::Ref(reference) => self.let_flow(&reference.name),
                    _ => self.last_flow.take(),
                };
                let types = flow.as_ref().map(crate::fields::flow_field_types);
                self.var_types
                    .push((construct.name.clone(), types.unwrap_or_default()));
                let body = self.block(index, &construct.body, &[&construct.name], true);
                self.var_types.pop();
                let body = body?;
                Ok(BoundStatement::Each(BoundEach {
                    source,
                    name: construct.name.clone(),
                    parallel: options.parallel,
                    atomic: options.atomic.unwrap_or(true),
                    body,
                    span: construct.span,
                }))
            }
            Statement::Repeat(construct) => {
                let options = self.loop_options(
                    "repeat",
                    &construct.options,
                    &["until", "every", "limit", "atomic"],
                )?;
                let Some(until) = options.until else {
                    return Err(BindError::new(
                        ErrorCode::MissingParam,
                        "`repeat` needs `until:` with a condition",
                    )
                    .at(construct.span)
                    .expected(&["until: <bool>".to_owned()]));
                };
                let body = self.block(index, &construct.body, &[], true)?;
                Ok(BoundStatement::Repeat(BoundRepeat {
                    until,
                    every_ms: options.every_ms,
                    limit: options.limit,
                    atomic: options.atomic.unwrap_or(true),
                    body,
                    span: construct.span,
                }))
            }
            Statement::While(construct) => {
                let options =
                    self.loop_options("while", &construct.options, &["limit", "atomic"])?;
                let cond = self.condition(&construct.cond)?;
                let body = self.block(index, &construct.body, &[], true)?;
                Ok(BoundStatement::While(BoundWhile {
                    cond,
                    limit: options.limit,
                    atomic: options.atomic.unwrap_or(true),
                    body,
                    span: construct.span,
                }))
            }
            Statement::Break(jump) | Statement::Continue(jump) => {
                let word = if matches!(statement, Statement::Break(_)) {
                    "break"
                } else {
                    "continue"
                };
                if self.loops == 0 {
                    return Err(BindError::new(
                        ErrorCode::Arg,
                        format!("`{word}` is allowed only inside a loop"),
                    )
                    .at(jump.span));
                }
                let bound = BoundJump { span: jump.span };
                Ok(if word == "break" {
                    BoundStatement::Break(bound)
                } else {
                    BoundStatement::Continue(bound)
                })
            }
            Statement::Steps(construct) => self.steps(index, &construct.body, construct.span),
            Statement::Define(construct) => {
                if self.nesting > 0 {
                    return Err(BindError::new(
                        ErrorCode::Arg,
                        "`define` stands at the top of the program, not inside a block",
                    )
                    .at(construct.span)
                    .help("syntax"));
                }
                let params = self.declarations(&construct.params)?;
                if self.catalog.command(&construct.name).is_some() {
                    return Err(BindError::new(
                        ErrorCode::Arg,
                        format!(
                            "`{}` is a command; choose another name for the function",
                            construct.name
                        ),
                    )
                    .at(construct.span));
                }
                if self
                    .functions
                    .iter()
                    .any(|known| known.name == construct.name)
                {
                    return Err(BindError::new(
                        ErrorCode::Arg,
                        format!("the function `{}` is already defined", construct.name),
                    )
                    .at(construct.span));
                }
                self.functions.push(Function {
                    name: construct.name.clone(),
                    params: params.clone(),
                    changes: false,
                });
                let body = self.function_body(index, &construct.body, &params)?;
                let changes = self.changes(&body);
                if let Some(known) = self
                    .functions
                    .iter_mut()
                    .find(|known| known.name == construct.name)
                {
                    known.changes = changes;
                }
                Ok(BoundStatement::Define(BoundDefine {
                    name: construct.name.clone(),
                    params,
                    body,
                    span: construct.span,
                }))
            }
            Statement::Params(construct) => {
                if index != 0 || self.nesting != 0 {
                    return Err(BindError::new(
                        ErrorCode::Arg,
                        "`params` is the first statement of a program",
                    )
                    .at(construct.span));
                }
                let params = self.declarations(&construct.params)?;
                for param in &params {
                    self.lets.push((param.name.clone(), Flow::any()));
                }
                Ok(BoundStatement::Params(BoundParams {
                    params,
                    span: construct.span,
                }))
            }
            _ => Err(unsupported("statement")),
        }
    }

    /// Binds a `steps` block. A `verify` statement that ends the block is
    /// the check of the whole block: it is bound as the `verify` stage of
    /// the block, not as a step.
    pub(crate) fn steps(
        &mut self,
        index: usize,
        body: &[Statement],
        span: Option<Span>,
    ) -> Result<BoundStatement, BindError> {
        let (steps, verify) = match body.split_last() {
            Some((last, rest)) if is_block_verify(last) => (rest, Some(last)),
            _ => (body, None),
        };
        if let Some(statement) = verify
            && steps.is_empty()
        {
            return Err(BindError::new(
                ErrorCode::Arg,
                "`verify` ends a `steps` block that has at least one step before it",
            )
            .at(statement_span(statement))
            .help("verify"));
        }
        if let Some(statement) = verify
            && self.nesting > 0
        {
            return Err(BindError::new(
                ErrorCode::Arg,
                "`verify` ends a `steps` block or a script at the top of the program, not a block inside another construct",
            )
            .at(statement_span(statement))
            .help("verify"));
        }
        let bound = self.block(index, steps, &[], false)?;
        let verify = match verify {
            Some(Statement::Pipeline(pipeline)) => Some(self.block_verify(pipeline)?),
            _ => None,
        };
        Ok(BoundStatement::Steps(BoundSteps {
            body: bound,
            verify,
            span,
        }))
    }

    /// Binds the `verify` statement that ends a block or a script. It reads
    /// the effect of every step before it.
    fn block_verify(&mut self, pipeline: &Pipeline) -> Result<BoundStage, BindError> {
        let Head::Stage(stage) = &pipeline.head else {
            return Err(unsupported("verify statement"));
        };
        let mut bound = self.command(stage, &Flow::Open)?;
        match (bound.pop(), bound.is_empty()) {
            (Some(mut verify), true) => {
                verify.stage.phase = Phase::Verify;
                Ok(verify.stage)
            }
            _ => Err(unsupported("verify statement")),
        }
    }

    /// Binds the statements of a script that ends with a `verify` statement
    /// as one `steps` block: the statements after the leading `params` and
    /// `define` statements are the steps, so that all of them stand or fall
    /// together. `None` when the script does not end with such a `verify`.
    pub(crate) fn script_steps(
        &mut self,
        statements: &[Statement],
    ) -> Option<Result<Vec<BoundStatement>, BindError>> {
        let head = verified_script_head(statements)?;
        Some(self.script_block(statements, head))
    }

    fn script_block(
        &mut self,
        statements: &[Statement],
        head: usize,
    ) -> Result<Vec<BoundStatement>, BindError> {
        let mut bound = Vec::with_capacity(head + 1);
        for (index, statement) in statements.iter().take(head).enumerate() {
            bound.push(self.statement(index, statement)?);
        }
        bound.push(self.steps(head, &statements[head..], None)?);
        Ok(bound)
    }

    /// Binds the statements of a block in a scope of their own: names
    /// defined inside are not visible after the block, and corrections are
    /// not offered inside.
    fn block(
        &mut self,
        index: usize,
        body: &[Statement],
        variables: &[&str],
        in_loop: bool,
    ) -> Result<Vec<BoundStatement>, BindError> {
        let lets = self.lets.len();
        let vars = self.vars.len();
        for name in variables {
            self.vars.push((*name).to_owned());
            self.lets.push(((*name).to_owned(), Flow::any()));
        }
        self.nesting += 1;
        self.loops += usize::from(in_loop);
        let mut bound = Vec::with_capacity(body.len());
        let mut failure = None;
        for statement in body {
            match self.statement(index, statement) {
                Ok(statement) => bound.push(statement),
                Err(error) => {
                    failure = Some(error);
                    break;
                }
            }
        }
        self.loops -= usize::from(in_loop);
        self.nesting -= 1;
        self.lets.truncate(lets);
        self.vars.truncate(vars);
        match failure {
            Some(error) => Err(error),
            None => Ok(bound),
        }
    }

    /// Binds the body of a function: its parameters are its only names.
    fn function_body(
        &mut self,
        index: usize,
        body: &[Statement],
        params: &[BoundParam],
    ) -> Result<Vec<BoundStatement>, BindError> {
        let lets = std::mem::take(&mut self.lets);
        let vars = std::mem::take(&mut self.vars);
        let loops = std::mem::take(&mut self.loops);
        let isolated = std::mem::replace(&mut self.isolated, true);
        for param in params {
            self.lets.push((param.name.clone(), Flow::any()));
        }
        let bound = self.block(index, body, &[], false);
        self.lets = lets;
        self.vars = vars;
        self.loops = loops;
        self.isolated = isolated;
        bound
    }

    /// Binds the declared parameters of a function or of a script.
    fn declarations(
        &mut self,
        params: &[nurt_contracts::ast::Param],
    ) -> Result<Vec<BoundParam>, BindError> {
        let mut bound: Vec<BoundParam> = Vec::with_capacity(params.len());
        for param in params {
            if bound.iter().any(|known| known.name == param.name) {
                return Err(BindError::new(
                    ErrorCode::Arg,
                    format!("the parameter `{}` is declared twice", param.name),
                )
                .at(param.span));
            }
            let ty = ParamType::parse(&param.ty).map_err(|error| {
                BindError::new(
                    ErrorCode::Type,
                    format!("`{}` is not a type: {error}", param.ty),
                )
                .at(param.span)
                .expected(&type_names())
            })?;
            let default = match &param.default {
                Some(default) => Some(self.value(
                    default,
                    &ty,
                    Place {
                        command: "params",
                        param: &param.name,
                        per_record: false,
                    },
                )?),
                None => None,
            };
            bound.push(BoundParam {
                name: param.name.clone(),
                ty: param.ty.clone(),
                default,
            });
        }
        Ok(bound)
    }

    /// Binds the condition of a construct and checks that it is `bool`.
    fn condition(&mut self, expr: &Expr) -> Result<BoundExpr, BindError> {
        let bound = self.construct_expression(expr)?;
        match self.condition_kind(&bound) {
            Kind::Other(found) => Err(BindError::new(
                ErrorCode::Type,
                format!("a condition is `bool`, found {found}; compare the value with `==`, `<` or `exists`"),
            )
            .at(crate::cast::expr_span(expr))
            .expected(&["bool".to_owned()])),
            Kind::Bool | Kind::Unknown => {
                let scope = crate::fieldcheck::Scope {
                    vars: &self.var_types,
                };
                match scope.misuse(&bound) {
                    Some(problem) => Err(BindError::new(ErrorCode::Type, problem)
                        .at(crate::cast::expr_span(expr))),
                    None => Ok(bound),
                }
            }
        }
    }

    /// What a condition is: as `kind_of`, and for a field of a loop variable
    /// the type the output record of the source command declares.
    fn condition_kind(&self, expr: &BoundExpr) -> Kind {
        let kind = kind_of(expr);
        if kind != Kind::Unknown {
            return kind;
        }
        let BoundExpr::Ref(reference) = expr else {
            return kind;
        };
        let [field] = reference.fields.as_slice() else {
            return kind;
        };
        let Some((_, types)) = self
            .var_types
            .iter()
            .rev()
            .find(|(name, _)| name == &reference.name)
        else {
            return kind;
        };
        match types.get(field.as_str()) {
            Some(nurt_types::ValueType::Bool) | None => Kind::Unknown,
            Some(_) => Kind::Other("a field that is not `bool`"),
        }
    }

    /// Whether the statements change the world or run a program, calls of
    /// functions defined earlier included.
    fn changes(&self, body: &[BoundStatement]) -> bool {
        body.iter().any(|statement| match statement {
            BoundStatement::Pipeline(pipeline) => self.pipeline_changes(pipeline),
            BoundStatement::Let(binding) => self.pipeline_changes(&binding.value),
            BoundStatement::When(construct) => {
                construct
                    .branches
                    .iter()
                    .any(|branch| self.changes(&branch.body))
                    || construct
                        .otherwise
                        .as_deref()
                        .is_some_and(|body| self.changes(body))
            }
            BoundStatement::Each(construct) => self.changes(&construct.body),
            BoundStatement::Repeat(construct) => self.changes(&construct.body),
            BoundStatement::While(construct) => self.changes(&construct.body),
            BoundStatement::Steps(construct) => self.changes(&construct.body),
            _ => false,
        })
    }

    fn pipeline_changes(&self, pipeline: &nurt_contracts::bound::BoundPipeline) -> bool {
        let called = match &pipeline.head {
            nurt_contracts::bound::BoundHead::Call(call) => self
                .functions
                .iter()
                .any(|known| known.name == call.name && known.changes),
            _ => false,
        };
        called
            || pipeline
                .head_phase()
                .into_iter()
                .chain(pipeline.stages.iter().map(|stage| stage.phase))
                .any(Phase::is_effect)
    }

    /// Binds the records of an `each`: a list, a reference or a reading
    /// pipeline in parentheses.
    fn sequence(&mut self, expr: &Expr) -> Result<BoundExpr, BindError> {
        let bound = self.construct_expression(expr)?;
        match kind_of_sequence(&bound) {
            Some(found) => Err(BindError::new(
                ErrorCode::Type,
                format!("`each` visits a list of records, found {found}"),
            )
            .at(crate::cast::expr_span(expr))
            .expected(&["list".to_owned()])),
            None => Ok(bound),
        }
    }

    /// Binds an expression of a construct: loop variables are read without
    /// `@`, a reading pipeline in parentheses is a value and `exit_code` is
    /// the exit code of the last program run.
    fn construct_expression(&mut self, expr: &Expr) -> Result<BoundExpr, BindError> {
        let mut rewritten = expr.clone();
        let lets = self.lets.len();
        let vars = self.vars.len();
        self.vars.push(EXIT_CODE.to_owned());
        if self.let_flow(EXIT_CODE).is_none() {
            self.lets.push((EXIT_CODE.to_owned(), Flow::any()));
        }
        rewrite_expr(&mut rewritten, &self.vars);
        let sub = std::mem::replace(&mut self.allow_sub, true);
        let bound = self.expression(&rewritten);
        self.allow_sub = sub;
        self.lets.truncate(lets);
        self.vars.truncate(vars);
        bound
    }

    /// Checks the options of a loop against the names `allowed`.
    fn loop_options(
        &mut self,
        construct: &str,
        options: &[Arg],
        allowed: &[&str],
    ) -> Result<LoopOptions, BindError> {
        let mut seen: Vec<&str> = Vec::new();
        let mut checked = LoopOptions::default();
        for option in options {
            let Some(name) = option.name.as_deref() else {
                return Err(BindError::new(
                    ErrorCode::Arg,
                    format!("an option of `{construct}` is written as `name: value`"),
                )
                .at(option.span));
            };
            if !allowed.contains(&name) {
                let index = NameIndex::new(
                    allowed
                        .iter()
                        .map(|known| NameEntry::name((*known).to_owned(), NameKind::Param)),
                );
                return Err(BindError::new(
                    ErrorCode::UnknownParam,
                    format!("`{construct}` has no option `{name}`"),
                )
                .at(option.span)
                .found(name)
                .expected(&expected(name, &index, NameKind::Param, EXPECTED_LIMIT)));
            }
            if seen.contains(&name) {
                return Err(BindError::new(
                    ErrorCode::ParamConflict,
                    format!("the option `{name}` of `{construct}` is written twice"),
                )
                .at(option.span));
            }
            seen.push(name);
            match name {
                "parallel" => {
                    let value = integer_option(&option.value, "parallel")?;
                    checked.parallel = Some(u32::try_from(value).map_err(|_| {
                        option_error("parallel", "an integer from 1 to 4294967295", option)
                    })?);
                    if value < 1 {
                        return Err(option_error("parallel", "an integer of at least 1", option));
                    }
                }
                "atomic" => match &option.value {
                    Expr::Bool { v, .. } => checked.atomic = Some(*v),
                    _ => return Err(option_error("atomic", "`true` or `false`", option)),
                },
                "every" => match &option.value {
                    Expr::Dur { v, .. } => checked.every_ms = Some(*v),
                    _ => return Err(option_error("every", "a duration such as `5s`", option)),
                },
                "limit" => {
                    checked.limit = Some(match &option.value {
                        Expr::Dur { v, .. } => BoundLimit::Time { ms: *v },
                        Expr::Int { v, .. } if *v >= 0 => BoundLimit::Iterations {
                            n: u64::try_from(*v).unwrap_or(0),
                        },
                        _ => {
                            return Err(option_error(
                                "limit",
                                "a duration such as `2m` or a number of iterations",
                                option,
                            ));
                        }
                    });
                }
                _ => checked.until = Some(self.condition(&option.value)?),
            }
        }
        Ok(checked)
    }

    /// Binds a call of a defined function, `None` when the stage names no
    /// function.
    pub(crate) fn call(&mut self, stage: &Stage) -> Option<Result<BoundCall, BindError>> {
        let function = self
            .functions
            .iter()
            .find(|known| known.name == stage.name)?
            .clone();
        Some(self.bind_call(&function, stage))
    }

    fn bind_call(&mut self, function: &Function, stage: &Stage) -> Result<BoundCall, BindError> {
        let params = &function.params;
        let mut slots: Vec<Option<BoundExpr>> = vec![None; params.len()];
        let mut next = 0;
        for arg in &stage.args {
            let slot = match &arg.name {
                Some(name) => params
                    .iter()
                    .position(|param| &param.name == name)
                    .ok_or_else(|| unknown_parameter(function, name, arg.span))?,
                None => {
                    if let Expr::Ident { v, .. } = &arg.value
                        && let Some(found) = params
                            .iter()
                            .position(|param| &param.name == v && param.ty == "bool")
                        && slots[found].is_none()
                    {
                        slots[found] = Some(BoundExpr::Bool { v: true });
                        continue;
                    }
                    if let Expr::Ident { v, .. } = &arg.value
                        && let Some(found) = params
                            .iter()
                            .position(|param| &param.name == v && param.ty != "bool")
                        && slots[found].is_none()
                        && !params.iter().any(|param| {
                            param.ty.starts_with("enum") && param.ty.contains(v.as_str())
                        })
                    {
                        return Err(missing_value(&params[found], arg.span));
                    }
                    while next < params.len() && slots[next].is_some() {
                        next += 1;
                    }
                    if next >= params.len() {
                        return Err(BindError::new(
                            ErrorCode::Arity,
                            format!(
                                "`{}` takes {} argument(s), more were given",
                                function.name,
                                params.len()
                            ),
                        )
                        .at(arg.span));
                    }
                    next
                }
            };
            if slots[slot].is_some() {
                return Err(BindError::new(
                    ErrorCode::ParamConflict,
                    format!(
                        "the parameter `{}` of `{}` is given twice",
                        params[slot].name, function.name
                    ),
                )
                .at(arg.span));
            }
            let ty = ParamType::parse(&params[slot].ty).map_err(|error| {
                BindError::new(
                    ErrorCode::Type,
                    format!("`{}` is not a type: {error}", params[slot].ty),
                )
            })?;
            let mut value = arg.value.clone();
            rewrite_expr(&mut value, &self.vars);
            slots[slot] = Some(self.value(
                &value,
                &ty,
                Place {
                    command: &function.name,
                    param: &params[slot].name,
                    per_record: false,
                },
            )?);
        }
        let mut args = Vec::with_capacity(params.len());
        for (param, slot) in params.iter().zip(slots) {
            match (slot, &param.default) {
                (Some(value), _) => args.push(BoundArg::given(param.name.clone(), value)),
                (None, Some(default)) => {
                    args.push(BoundArg::from_default(param.name.clone(), default.clone()));
                }
                (None, None) => {
                    return Err(BindError::new(
                        ErrorCode::MissingParam,
                        format!("`{}` needs `{}: {}`", function.name, param.name, param.ty),
                    )
                    .at(stage.span)
                    .expected(std::slice::from_ref(&param.ty)));
                }
            }
        }
        Ok(BoundCall {
            name: function.name.clone(),
            args,
            span: stage.span,
        })
    }

    /// Binds a reading pipeline written in parentheses inside an
    /// expression of a construct.
    pub(crate) fn value_pipeline(
        &mut self,
        pipeline: &Pipeline,
        span: Option<Span>,
    ) -> Result<BoundExpr, BindError> {
        self.value_pipeline_of(pipeline, span, false)
    }

    /// Binds a pipeline written in parentheses where an argument takes a
    /// text or a path: its value is the output of the pipeline. Besides a
    /// reading pipeline it may be a `run`, whose value is its standard output.
    pub(crate) fn output_pipeline(
        &mut self,
        pipeline: &Pipeline,
        span: Option<Span>,
    ) -> Result<BoundExpr, BindError> {
        let value = self.value_pipeline_of(pipeline, span, true)?;
        Ok(BoundExpr::Call {
            function: nurt_contracts::bound::OUTPUT_OF.to_owned(),
            args: vec![value],
        })
    }

    fn value_pipeline_of(
        &mut self,
        pipeline: &Pipeline,
        span: Option<Span>,
        allow_run: bool,
    ) -> Result<BoundExpr, BindError> {
        let bound = self.sub_pipeline(pipeline)?;
        let calls_changing = matches!(
            &bound.head,
            nurt_contracts::bound::BoundHead::Call(call)
                if self.functions.iter().any(|known| known.name == call.name && known.changes)
        );
        let head_stage = match &bound.head {
            nurt_contracts::bound::BoundHead::Stage(stage) => Some(stage),
            _ => None,
        };
        let effects: Vec<&nurt_contracts::bound::BoundStage> = head_stage
            .into_iter()
            .chain(&bound.stages)
            .filter(|stage| stage.phase.is_effect())
            .collect();
        let only_run = allow_run && effects.iter().all(|stage| stage.name == "run");
        let unknown_action = !only_run && self.stage_with_open_action(&bound);
        let changing = calls_changing || unknown_action || (!effects.is_empty() && !only_run);
        if changing {
            return Err(BindError::new(
                ErrorCode::Type,
                if allow_run {
                    "a pipeline in parentheses where a text is taken only reads or runs a program; move the change to a statement"
                } else {
                    "a pipeline in an expression only reads; move the change to a statement"
                },
            )
            .at(span));
        }
        Ok(BoundExpr::Sub { p: bound })
    }
}

impl Binder<'_> {
    /// Whether a stage of the pipeline has actions that change the world and
    /// takes the value that picks the action from a name or an expression, so
    /// that its effect is not known before the run (`method: @m`).
    fn stage_with_open_action(&self, pipeline: &nurt_contracts::bound::BoundPipeline) -> bool {
        use nurt_contracts::spec::ParamType;
        let head = match &pipeline.head {
            nurt_contracts::bound::BoundHead::Stage(stage) => Some(stage),
            _ => None,
        };
        head.into_iter().chain(&pipeline.stages).any(|stage| {
            let Some(spec) = self.catalog.command(&stage.name) else {
                return false;
            };
            crate::phase::may_affect(spec)
                && stage.args.iter().any(|arg| {
                    let picks = spec.effects.iter().any(|action| action.action == arg.name)
                        || spec
                            .param(&arg.name)
                            .is_some_and(|param| matches!(param.ty, ParamType::Enum(_)));
                    picks
                        && matches!(
                            arg.value,
                            BoundExpr::Ref(_)
                                | BoundExpr::Field { .. }
                                | BoundExpr::Call { .. }
                                | BoundExpr::Bin { .. }
                                | BoundExpr::Un { .. }
                                | BoundExpr::Sub { .. }
                        )
                })
        })
    }
}

trait HeadPhase {
    fn head_phase(&self) -> Option<Phase>;
}

impl HeadPhase for nurt_contracts::bound::BoundPipeline {
    fn head_phase(&self) -> Option<Phase> {
        match &self.head {
            nurt_contracts::bound::BoundHead::Stage(stage) => Some(stage.phase),
            _ => None,
        }
    }
}

fn type_names() -> Vec<String> {
    ScalarType::ALL
        .iter()
        .map(|scalar| format!("{scalar:?}").to_lowercase())
        .collect()
}

/// A parameter named without a value that is not `bool`.
fn missing_value(param: &BoundParam, span: Option<Span>) -> BindError {
    BindError::new(
        ErrorCode::MissingParam,
        format!(
            "`{}` needs a value: write `{}: <{}>`; only a parameter of type bool is given without one",
            param.name, param.name, param.ty
        ),
    )
    .at(span)
    .found(param.name.clone())
    .expected(std::slice::from_ref(&param.ty))
    .help("syntax")
}

fn unknown_parameter(function: &Function, name: &str, span: Option<Span>) -> BindError {
    let index = NameIndex::new(
        function
            .params
            .iter()
            .map(|param| NameEntry::name(param.name.clone(), NameKind::Param)),
    );
    BindError::new(
        ErrorCode::UnknownParam,
        format!("`{}` has no parameter `{name}`", function.name),
    )
    .at(span)
    .found(name)
    .expected(&expected(name, &index, NameKind::Param, EXPECTED_LIMIT))
}

fn option_error(name: &str, wanted: &str, option: &Arg) -> BindError {
    BindError::new(ErrorCode::Type, format!("the option `{name}` is {wanted}"))
        .at(option.span)
        .expected(&[wanted.to_owned()])
}

fn integer_option(expr: &Expr, name: &str) -> Result<i64, BindError> {
    match expr {
        Expr::Int { v, .. } => Ok(*v),
        other => Err(BindError::new(
            ErrorCode::Type,
            format!("the option `{name}` is an integer"),
        )
        .at(crate::cast::expr_span(other))),
    }
}

/// What the bound condition is, as far as it is known before the run.
fn kind_of(expr: &BoundExpr) -> Kind {
    match expr {
        BoundExpr::Bool { .. } => Kind::Bool,
        BoundExpr::Un { op: UnOp::Not, .. } => Kind::Bool,
        BoundExpr::Bin { op, .. } => match op {
            BinOp::Eq
            | BinOp::Ne
            | BinOp::Lt
            | BinOp::Le
            | BinOp::Gt
            | BinOp::Ge
            | BinOp::Match
            | BinOp::NotMatch
            | BinOp::In
            | BinOp::And
            | BinOp::Or => Kind::Bool,
            _ => Kind::Other("a value"),
        },
        BoundExpr::Call { function, .. } if function == "exists" => Kind::Bool,
        BoundExpr::Sub { .. } => Kind::Other("the result of a pipeline"),
        BoundExpr::Ref(reference) if reference.name == EXIT_CODE && reference.fields.is_empty() => {
            Kind::Other("an exit code")
        }
        BoundExpr::Null => Kind::Other("null"),
        BoundExpr::Int { .. } | BoundExpr::Num { .. } => Kind::Other("a number"),
        BoundExpr::Text { .. } | BoundExpr::Path { .. } => Kind::Other("text"),
        BoundExpr::List { .. } => Kind::Other("a list"),
        BoundExpr::Map { .. } => Kind::Other("a map"),
        _ => Kind::Unknown,
    }
}

/// Names what a bound expression is when it cannot be a list of records.
fn kind_of_sequence(expr: &BoundExpr) -> Option<&'static str> {
    match expr {
        BoundExpr::Null => Some("null"),
        BoundExpr::Bool { .. } => Some("a bool"),
        BoundExpr::Int { .. } | BoundExpr::Num { .. } => Some("a number"),
        BoundExpr::Text { .. } | BoundExpr::Path { .. } => Some("text"),
        BoundExpr::Map { .. } => Some("a map"),
        _ => None,
    }
}

/// Replaces the names of `vars` by references: `f` becomes `@f` and `f.path`
/// becomes `@f.path`.
pub(crate) fn rewrite_expr(expr: &mut Expr, vars: &[String]) {
    if vars.is_empty() {
        return;
    }
    if let Some(reference) = variable(expr, vars) {
        *expr = Expr::Ref(reference);
        return;
    }
    match expr {
        Expr::Field { of: Some(of), .. } => rewrite_expr(of, vars),
        Expr::Call { args, .. } => args.iter_mut().for_each(|arg| rewrite_expr(arg, vars)),
        Expr::Un { x, .. } | Expr::Spread { x, .. } => rewrite_expr(x, vars),
        Expr::Bin { l, r, .. } => {
            rewrite_expr(l, vars);
            rewrite_expr(r, vars);
        }
        Expr::List { items, .. } => items.iter_mut().for_each(|item| rewrite_expr(item, vars)),
        Expr::Map { entries, .. } => entries
            .iter_mut()
            .for_each(|MapEntry { v, .. }| rewrite_expr(v, vars)),
        Expr::Sub { p, .. } => rewrite_pipeline(p, vars),
        _ => {}
    }
}

/// Rewrites the arguments of every stage of a pipeline.
pub(crate) fn rewrite_pipeline(pipeline: &mut Pipeline, vars: &[String]) {
    if let nurt_contracts::ast::Head::Stage(stage) = &mut pipeline.head {
        rewrite_stage(stage, vars);
    }
    for stage in &mut pipeline.stages {
        rewrite_stage(stage, vars);
    }
}

fn rewrite_stage(stage: &mut Stage, vars: &[String]) {
    for arg in &mut stage.args {
        rewrite_expr(&mut arg.value, vars);
    }
}

/// The reference a variable written without `@` stands for.
fn variable(expr: &Expr, vars: &[String]) -> Option<Ref> {
    match expr {
        Expr::Ident { v, span } if vars.contains(v) => Some(Ref {
            name: v.clone(),
            fields: Vec::new(),
            span: *span,
        }),
        Expr::Field {
            name,
            of: Some(of),
            span,
        } => {
            let mut reference = variable(of, vars)?;
            reference.fields.push(name.clone());
            reference.span = *span;
            Some(reference)
        }
        _ => None,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
