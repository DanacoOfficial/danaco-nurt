// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::eval
// Responsibility:   Evaluation of expressions and assignment targets.
// Dependencies:     nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Evaluation of expressions.
//!
//! An expression yields one [`Value`]. Statements, pipelines and commands
//! inside an expression (`$(…)`, `@(…)`, `(…)`) run through the statement
//! executor and their output is collected: nothing is `AutomationNull`, one
//! object is that object and several objects are an `object[]`.

use std::str::FromStr;
use std::sync::Arc;

use num_bigint::BigInt;
use nurt_ps_syntax::Span;
use nurt_ps_syntax::ast::{
    AssignmentOperator, BinaryOperator, CommandBaseAst, ExpandablePart, ExpressionAst,
    HashtableAst, PipelineBaseAst, StatementAst, UnaryOperator, VariableExpressionAst,
};
use nurt_ps_syntax::literal::{Constant, ScopeQualifier, VariablePath};
use rust_decimal::Decimal;

use crate::convert::{float_of, int_of};
use crate::error::{ErrorCategory, RuntimeError};
use crate::interp::{Collect, Flow, Interp, R, Sink, rt_err};
use crate::types::TypeRef;
use crate::value::{
    PsArray, PsHashtable, PsReference, PsTimeSpan, ScriptBlockValue, Value, new_cell,
};

/// A target an expression can read and write.
#[derive(Clone)]
pub(crate) enum Place {
    /// A variable.
    Var(VariablePath),
    /// A member of a value.
    Member {
        /// The object.
        target: Value,
        /// The member name.
        name: String,
    },
    /// A static member of a type.
    Static {
        /// The type.
        ty: TypeRef,
        /// The member name.
        name: String,
    },
    /// An element of a collection.
    Index {
        /// The collection.
        target: Value,
        /// The index.
        index: Value,
    },
}

/// The value of collected output: nothing is `AutomationNull`, one object is
/// that object, several are an array.
pub(crate) fn value_of_output(mut items: Vec<Value>) -> Value {
    match items.len() {
        0 => Value::AutomationNull,
        1 => items.remove(0),
        _ => Value::array(items),
    }
}

/// The typed value of a number literal.
pub(crate) fn constant_value(constant: &Constant) -> Value {
    match constant {
        Constant::SByte(v) => Value::SByte(*v),
        Constant::Byte(v) => Value::Byte(*v),
        Constant::Int16(v) => Value::Int16(*v),
        Constant::UInt16(v) => Value::UInt16(*v),
        Constant::Int32(v) => Value::Int32(*v),
        Constant::UInt32(v) => Value::UInt32(*v),
        Constant::Int64(v) => Value::Int64(*v),
        Constant::UInt64(v) => Value::UInt64(*v),
        Constant::Double(v) => Value::Double(*v),
        Constant::Decimal(text) => Value::Decimal(Decimal::from_str(text).unwrap_or(Decimal::ZERO)),
        Constant::BigInt(text) => Value::BigInt(Arc::new(
            BigInt::from_str(text).unwrap_or_else(|_| BigInt::from(0)),
        )),
    }
}

impl Interp {
    /// The position of `span` in the running code.
    pub(crate) fn position_at(&self, span: Span) -> crate::error::ScriptPosition {
        let frame = self.frame();
        let source: &str = &frame.source;
        let offset = (span.start.offset as usize).min(source.len());
        let line_start = source[..offset].rfind('\n').map_or(0, |index| index + 1);
        let line_end = source[line_start..]
            .find('\n')
            .map_or(source.len(), |index| line_start + index);
        crate::error::ScriptPosition {
            file: frame.file.clone(),
            span,
            line_text: source[line_start..line_end]
                .trim_end_matches('\r')
                .to_owned(),
        }
    }

    /// Attaches the position of `span` to a runtime error that has none.
    pub(crate) fn at_span<T>(&self, span: Span, result: R<T>) -> R<T> {
        match result {
            Err(Flow::Error(mut error)) if error.position.is_none() => {
                error.position = Some(self.position_at(span));
                Err(Flow::Error(error))
            }
            other => other,
        }
    }

    /// Runs a pipeline and collects what it writes.
    pub(crate) fn collect_pipeline(&mut self, pipeline: &PipelineBaseAst) -> R<Vec<Value>> {
        let mut sink = Collect::default();
        self.exec_pipeline_base(pipeline, &mut sink)?;
        Ok(sink.0)
    }

    /// Runs statements and collects what they write.
    pub(crate) fn collect_statements(&mut self, statements: &[StatementAst]) -> R<Vec<Value>> {
        let mut sink = Collect::default();
        self.exec_statements(statements, &mut sink)?;
        Ok(sink.0)
    }

    /// The value of a statement used as an expression.
    pub(crate) fn statement_value(&mut self, statement: &StatementAst) -> R<Value> {
        if let StatementAst::Pipeline(PipelineBaseAst::Pipeline(pipeline)) = statement
            && let [CommandBaseAst::Expression(element)] = pipeline.pipeline_elements.as_slice()
            && !pipeline.background
            && element.redirections.is_empty()
        {
            return self.eval_expr(&element.expression);
        }
        let mut sink = Collect::default();
        self.exec_statement(statement, &mut sink)?;
        Ok(value_of_output(sink.0))
    }

    /// Evaluates the pipeline as a value.
    fn pipeline_value(&mut self, pipeline: &PipelineBaseAst) -> R<Value> {
        if let PipelineBaseAst::Assignment(assignment) = pipeline {
            return self.exec_assignment(assignment);
        }
        if let PipelineBaseAst::Pipeline(inner) = pipeline
            && let [CommandBaseAst::Expression(element)] = inner.pipeline_elements.as_slice()
            && !inner.background
            && element.redirections.is_empty()
        {
            return self.eval_expr(&element.expression);
        }
        let items = self.collect_pipeline(pipeline)?;
        Ok(value_of_output(items))
    }

    /// Evaluates an expression.
    pub(crate) fn eval_expr(&mut self, expression: &ExpressionAst) -> R<Value> {
        match expression {
            ExpressionAst::Constant(node) => Ok(constant_value(&node.value)),
            ExpressionAst::StringConstant(node) => Ok(Value::from(node.value.as_str())),
            ExpressionAst::ExpandableString(node) => {
                let mut text = String::new();
                for part in &node.parts {
                    match part {
                        ExpandablePart::Text(literal) => text.push_str(literal),
                        ExpandablePart::Expression(inner) => {
                            let value = self.eval_expr(inner)?;
                            text.push_str(&self.text_of(&value));
                        }
                    }
                }
                Ok(Value::from(text))
            }
            ExpressionAst::Variable(node) => self.eval_variable(node),
            ExpressionAst::Type(node) => {
                let ty = self.resolve_type(&node.type_name).map_err(Flow::from)?;
                Ok(Value::Type(ty))
            }
            ExpressionAst::Convert(node) => {
                let type_name = node
                    .type_constraint
                    .type_name
                    .full_name()
                    .to_ascii_lowercase();
                if type_name == "ref" || type_name == "system.management.automation.psreference" {
                    if let ExpressionAst::Variable(variable) = node.child.as_ref() {
                        return Ok(Value::Reference(self.reference_to(&variable.variable_path)));
                    }
                    let value = self.eval_expr(&node.child)?;
                    return Ok(Value::Reference(PsReference {
                        cell: new_cell(value),
                    }));
                }
                if type_name == "ordered"
                    && let ExpressionAst::Hashtable(table) = node.child.as_ref()
                {
                    return self.eval_hashtable(table, true);
                }
                // `[pscustomobject]@{...}` builds a new object from the
                // literal in its order; a cast of a hashtable variable wraps
                // the hashtable, as in PowerShell.
                if type_name == "pscustomobject"
                    && let ExpressionAst::Hashtable(table) = node.child.as_ref()
                {
                    let ordered = self.eval_hashtable(table, true)?;
                    let result = self.to_custom_object(&ordered);
                    return self.at_span(node.span, result.map_err(Flow::from));
                }
                let result = (|| -> R<Value> {
                    let ty = self.resolve_type(&node.type_constraint.type_name)?;
                    let value = self.eval_expr(&node.child)?;
                    // A failed cast in an expression is a `RuntimeException`
                    // that carries the `PSInvalidCastException`, so that
                    // `catch [RuntimeException]` catches it as in PowerShell.
                    self.convert_value(&value, &ty).map_err(|error| -> Flow {
                        if error.exception_type
                            == "System.Management.Automation.PSInvalidCastException"
                        {
                            RuntimeError::new(
                                "System.Management.Automation.RuntimeException",
                                error.message.clone(),
                            )
                            .with_id(&error.error_id)
                            .with_category(error.category)
                            .with_inner(error)
                            .into()
                        } else {
                            error.into()
                        }
                    })
                })();
                self.at_span(node.span, result)
            }
            ExpressionAst::Attributed(node) => self.eval_expr(&node.child),
            ExpressionAst::Binary(node) => {
                let result = self.eval_binary(node.operator, &node.left, &node.right);
                self.at_span(node.error_position, result)
            }
            ExpressionAst::Unary(node) => {
                let result = self.eval_unary(node.operator, &node.child);
                self.at_span(node.span, result)
            }
            ExpressionAst::Ternary(node) => {
                let condition = self.eval_expr(&node.condition)?;
                if self.truth(&condition) {
                    self.eval_expr(&node.if_true)
                } else {
                    self.eval_expr(&node.if_false)
                }
            }
            ExpressionAst::Member(node) => {
                let result = self.eval_member(node);
                self.at_span(node.span, result)
            }
            ExpressionAst::InvokeMember(node) => {
                let result = self.eval_invoke(node);
                self.at_span(node.span, result)
            }
            ExpressionAst::Index(node) => {
                let result = (|| -> R<Value> {
                    let target = self.eval_expr(&node.target)?;
                    if node.null_conditional && target.is_null() {
                        return Ok(Value::Null);
                    }
                    let index = self.eval_expr(&node.index)?;
                    self.index_value(&target, &index)
                })();
                self.at_span(node.span, result)
            }
            ExpressionAst::Array(node) => {
                let items = self.collect_statements(&node.sub_expression.statements)?;
                Ok(Value::Array(PsArray::new(items)))
            }
            ExpressionAst::ArrayLiteral(node) => {
                let mut items = Vec::with_capacity(node.elements.len());
                for element in &node.elements {
                    let value = self.eval_expr(element)?;
                    items.push(match value {
                        Value::AutomationNull => Value::Null,
                        other => other,
                    });
                }
                Ok(Value::Array(PsArray::new(items)))
            }
            ExpressionAst::Hashtable(node) => self.eval_hashtable(node, false),
            ExpressionAst::ScriptBlock(node) => {
                let frame = self.frame();
                Ok(Value::ScriptBlock(Arc::new(ScriptBlockValue {
                    ast: node.script_block.clone(),
                    source: frame.source.clone(),
                    file: frame.file.clone(),
                    session_state: Some(frame.state),
                    is_filter: false,
                    captured: None,
                })))
            }
            ExpressionAst::Paren(node) => self.pipeline_value(&node.pipeline),
            ExpressionAst::SubExpression(node) => {
                let items = self.collect_statements(&node.sub_expression.statements)?;
                Ok(value_of_output(items))
            }
            ExpressionAst::Using(node) => self.eval_expr(&node.sub_expression),
            ExpressionAst::Error(_) => Err(rt_err("The expression could not be parsed.")),
        }
    }

    /// A reference to the variable named by `path`, created when missing.
    pub(crate) fn reference_to(&mut self, path: &VariablePath) -> PsReference {
        if let Some(variable) = self.find_variable(path) {
            return PsReference {
                cell: variable.cell,
            };
        }
        self.assign_var(path, Value::Null).ok();
        match self.find_variable(path) {
            Some(variable) => PsReference {
                cell: variable.cell,
            },
            None => PsReference {
                cell: new_cell(Value::Null),
            },
        }
    }

    /// Evaluates the variable expression.
    fn eval_variable(&mut self, node: &VariableExpressionAst) -> R<Value> {
        let path = &node.variable_path;
        let found = if path.scope == Some(ScopeQualifier::Using) {
            self.lookup_var(&format!("using:{}", path.name))
                .or_else(|| self.lookup_var(&path.name))
        } else {
            self.lookup_path(path)
        };
        match found {
            Some(value) => Ok(value),
            None => {
                if self.strict_version() >= 1 && path.drive.is_none() {
                    return Err(Flow::from(
                        RuntimeError::runtime(format!(
                            "The variable '${}' cannot be retrieved because it has not been set.",
                            path.name
                        ))
                        .with_id("VariableIsUndefined")
                        .with_category(ErrorCategory::InvalidOperation),
                    ));
                }
                Ok(Value::Null)
            }
        }
    }

    /// Evaluates the hashtable literal.
    fn eval_hashtable(&mut self, node: &HashtableAst, ordered: bool) -> R<Value> {
        let table = PsHashtable::new(ordered);
        for (key_expression, value_statement) in &node.key_value_pairs {
            let key = self.eval_expr(key_expression)?;
            if key.is_null() {
                return Err(rt_err("Key cannot be null. (Parameter 'key')"));
            }
            let value = self.statement_value(value_statement)?;
            let value = match value {
                Value::AutomationNull => Value::Null,
                other => other,
            };
            if table.contains_key(&key) {
                let text = self.text_of(&key);
                return Err(Flow::from(
                    RuntimeError::runtime(format!(
                        "Duplicate keys '{text}' are not allowed in hash literals."
                    ))
                    .with_id("DuplicateKeysInHashLiteral")
                    .with_category(ErrorCategory::InvalidOperation),
                ));
            }
            table.insert(key, value);
        }
        Ok(Value::Hashtable(table))
    }

    /// Evaluates the binary operation.
    fn eval_binary(
        &mut self,
        operator: BinaryOperator,
        left: &ExpressionAst,
        right: &ExpressionAst,
    ) -> R<Value> {
        match operator {
            BinaryOperator::And => {
                let l = self.eval_expr(left)?;
                if !self.truth(&l) {
                    return Ok(Value::Bool(false));
                }
                let r = self.eval_expr(right)?;
                Ok(Value::Bool(self.truth(&r)))
            }
            BinaryOperator::Or => {
                let l = self.eval_expr(left)?;
                if self.truth(&l) {
                    return Ok(Value::Bool(true));
                }
                let r = self.eval_expr(right)?;
                Ok(Value::Bool(self.truth(&r)))
            }
            BinaryOperator::Xor => {
                let l = self.eval_expr(left)?;
                let r = self.eval_expr(right)?;
                Ok(Value::Bool(self.truth(&l) != self.truth(&r)))
            }
            BinaryOperator::QuestionQuestion => {
                let l = self.eval_expr(left)?;
                if !l.is_null() {
                    return Ok(l);
                }
                self.eval_expr(right)
            }
            _ => {
                let l = self.eval_expr(left)?;
                let r = self.eval_expr(right)?;
                self.binary_op(operator, l, r)
            }
        }
    }

    /// Evaluates the unary operation.
    fn eval_unary(&mut self, operator: UnaryOperator, child: &ExpressionAst) -> R<Value> {
        match operator {
            UnaryOperator::PlusPlus
            | UnaryOperator::MinusMinus
            | UnaryOperator::PostfixPlusPlus
            | UnaryOperator::PostfixMinusMinus => {
                let place = self.resolve_place(child)?;
                let current = self.read_place(&place)?;
                let current = match current {
                    Value::Null | Value::AutomationNull => Value::Int32(0),
                    other => other,
                };
                let step = Value::Int32(1);
                let increment = matches!(
                    operator,
                    UnaryOperator::PlusPlus | UnaryOperator::PostfixPlusPlus
                );
                let updated = if increment {
                    self.binary_op(BinaryOperator::Plus, current.clone(), step)?
                } else {
                    self.binary_op(BinaryOperator::Minus, current.clone(), step)?
                };
                self.write_place(&place, updated.clone())?;
                if matches!(
                    operator,
                    UnaryOperator::PlusPlus | UnaryOperator::MinusMinus
                ) {
                    Ok(updated)
                } else {
                    Ok(match self.convert_for_postfix(&current) {
                        Some(number) => number,
                        None => current,
                    })
                }
            }
            _ => {
                let value = self.eval_expr(child)?;
                self.unary_op(operator, value)
            }
        }
    }

    /// Converts the value for the postfix operator.
    fn convert_for_postfix(&mut self, value: &Value) -> Option<Value> {
        match value {
            Value::String(_) => self.convert_prim(value, crate::convert::Prim::Int32).ok(),
            _ => None,
        }
    }

    /// Applies a unary operator to an evaluated operand.
    pub(crate) fn unary_op(&mut self, operator: UnaryOperator, value: Value) -> R<Value> {
        match operator {
            UnaryOperator::Not | UnaryOperator::Exclaim => Ok(Value::Bool(!self.truth(&value))),
            UnaryOperator::Bnot => {
                let number = match &value {
                    Value::String(_) | Value::Char(_) => {
                        self.convert_prim(&value, crate::convert::Prim::Int32)?
                    }
                    other => other.clone(),
                };
                match &number {
                    Value::Int32(n) => Ok(Value::Int32(!*n)),
                    Value::Int64(n) => Ok(Value::Int64(!*n)),
                    Value::UInt32(n) => Ok(Value::UInt32(!*n)),
                    Value::UInt64(n) => Ok(Value::UInt64(!*n)),
                    Value::Byte(n) => Ok(Value::Int32(i32::from(!*n))),
                    Value::SByte(n) => Ok(Value::Int32(i32::from(!*n))),
                    Value::Int16(n) => Ok(Value::Int32(i32::from(!*n))),
                    Value::UInt16(n) => Ok(Value::Int32(i32::from(!*n))),
                    other => match float_of(other).and_then(crate::convert::round_to_i128) {
                        Some(n) => Ok(Value::Int64(!num_traits::AsPrimitive::<i64>::as_(n))),
                        None => Err(rt_err("The operand of -bnot must be an integer.")),
                    },
                }
            }
            UnaryOperator::Minus => match &value {
                Value::TimeSpan(span) => Ok(Value::TimeSpan(PsTimeSpan::from_ticks(-span.ticks))),
                Value::Double(v) => Ok(Value::Double(-v)),
                Value::Single(v) => Ok(Value::Single(-v)),
                other => self.binary_op(BinaryOperator::Minus, Value::Int32(0), other.clone()),
            },
            UnaryOperator::Plus => match &value {
                v if v.is_numeric() => Ok(value),
                other => self.binary_op(BinaryOperator::Plus, Value::Int32(0), other.clone()),
            },
            UnaryOperator::Comma => Ok(Value::array(vec![match value {
                Value::AutomationNull => Value::Null,
                other => other,
            }])),
            UnaryOperator::Join => self.join_values(&value, ""),
            UnaryOperator::Isplit | UnaryOperator::Csplit => self.split_unary(&value),
            _ => Err(rt_err("The operator cannot be applied here.")),
        }
    }

    /// Returns the name of the member expression.
    fn member_name(&mut self, member: &ExpressionAst) -> R<String> {
        match member {
            ExpressionAst::StringConstant(node) => Ok(node.value.clone()),
            other => {
                let value = self.eval_expr(other)?;
                Ok(self.text_of(&value))
            }
        }
    }

    /// Evaluates the member access.
    fn eval_member(&mut self, node: &nurt_ps_syntax::ast::MemberExpressionAst) -> R<Value> {
        let name = self.member_name(&node.member)?;
        let target = self.eval_expr(&node.expression)?;
        if node.null_conditional && target.is_null() {
            return Ok(Value::Null);
        }
        if node.is_static {
            let ty = self.static_target(&target)?;
            return self.get_static_member(&ty, &name);
        }
        self.get_member(&target, &name)
    }

    /// Evaluates the method invocation.
    fn eval_invoke(&mut self, node: &nurt_ps_syntax::ast::InvokeMemberExpressionAst) -> R<Value> {
        let name = self.member_name(&node.member)?;
        let target = self.eval_expr(&node.expression)?;
        if node.null_conditional && target.is_null() {
            return Ok(Value::Null);
        }
        let mut args = Vec::with_capacity(node.arguments.len());
        for argument in &node.arguments {
            let value = self.eval_expr(argument)?;
            args.push(match value {
                Value::AutomationNull => Value::Null,
                other => other,
            });
        }
        if node.is_static {
            let ty = self.static_target(&target)?;
            return self.invoke_static_member(&ty, &name, args);
        }
        self.invoke_member(&target, &name, args)
    }

    /// Returns the type of the static target.
    fn static_target(&mut self, target: &Value) -> R<TypeRef> {
        match target {
            Value::Type(ty) => Ok(ty.clone()),
            Value::String(text) => Ok(self.resolve_type_text(text)?),
            other => {
                let text = self.text_of(other);
                Err(rt_err(format!("Unable to find type [{text}].")))
            }
        }
    }

    /// The place an expression names.
    pub(crate) fn resolve_place(&mut self, expression: &ExpressionAst) -> R<Place> {
        match expression {
            ExpressionAst::Variable(node) => Ok(Place::Var(node.variable_path.clone())),
            ExpressionAst::Convert(node) => self.resolve_place(&node.child),
            ExpressionAst::Attributed(node) => self.resolve_place(&node.child),
            ExpressionAst::Paren(node) => {
                if let PipelineBaseAst::Pipeline(pipeline) = node.pipeline.as_ref()
                    && let Some(CommandBaseAst::Expression(element)) =
                        pipeline.pipeline_elements.first()
                {
                    return self.resolve_place(&element.expression);
                }
                Err(rt_err("The expression is not a valid assignment target."))
            }
            ExpressionAst::Member(node) => {
                let name = self.member_name(&node.member)?;
                let target = self.eval_expr(&node.expression)?;
                if node.is_static {
                    let ty = self.static_target(&target)?;
                    Ok(Place::Static { ty, name })
                } else {
                    Ok(Place::Member { target, name })
                }
            }
            ExpressionAst::Index(node) => {
                let target = self.eval_expr(&node.target)?;
                let index = self.eval_expr(&node.index)?;
                Ok(Place::Index { target, index })
            }
            _ => Err(rt_err(
                "The assignment expression is not valid. The input to an assignment operator must be an object that is able to accept assignments, such as a variable or a property.",
            )),
        }
    }

    /// The current value of a place.
    pub(crate) fn read_place(&mut self, place: &Place) -> R<Value> {
        match place {
            Place::Var(path) => Ok(self.lookup_path(path).unwrap_or(Value::Null)),
            Place::Member { target, name } => self.get_member(target, name),
            Place::Static { ty, name } => self.get_static_member(ty, name),
            Place::Index { target, index } => self.index_value(target, index),
        }
    }

    /// Writes a value to a place.
    pub(crate) fn write_place(&mut self, place: &Place, value: Value) -> R<()> {
        match place {
            Place::Var(path) => {
                let value = match value {
                    Value::AutomationNull => Value::Null,
                    other => other,
                };
                Ok(self.assign_var(path, value)?)
            }
            Place::Member { target, name } => Ok(self.set_member_value(target, name, value)?),
            Place::Static { ty, name } => self.set_static_member(ty, name, value),
            Place::Index { target, index } => self.set_index_value(target, index, value),
        }
    }

    /// Performs an assignment statement and returns the assigned value.
    pub(crate) fn exec_assignment(
        &mut self,
        node: &nurt_ps_syntax::ast::AssignmentStatementAst,
    ) -> R<Value> {
        let result = self.exec_assignment_inner(node);
        self.at_span(node.span, result)
    }

    /// Executes the assignment statement.
    fn exec_assignment_inner(
        &mut self,
        node: &nurt_ps_syntax::ast::AssignmentStatementAst,
    ) -> R<Value> {
        if let ExpressionAst::ArrayLiteral(targets) = &node.left {
            let value = self.statement_value(&node.right)?;
            let items = match &value {
                Value::Array(array) => array.to_vec(),
                Value::AutomationNull => Vec::new(),
                other => vec![other.clone()],
            };
            let count = targets.elements.len();
            for (index, target) in targets.elements.iter().enumerate() {
                let item = if index + 1 == count && items.len() > count {
                    Value::array(items.get(index..).unwrap_or_default().to_vec())
                } else {
                    items.get(index).cloned().unwrap_or(Value::Null)
                };
                let place = self.resolve_place(target)?;
                self.write_place(&place, item)?;
            }
            return Ok(value);
        }
        let constraint = self.constraint_of_target(&node.left)?;
        let place = self.resolve_place(&node.left)?;
        let mut value = match node.operator {
            AssignmentOperator::Equals => self.statement_value(&node.right)?,
            AssignmentOperator::QuestionQuestionEquals => {
                let current = self.read_place(&place)?;
                if !current.is_null() {
                    return Ok(current);
                }
                self.statement_value(&node.right)?
            }
            other => {
                let current = self.read_place(&place)?;
                let right = self.statement_value(&node.right)?;
                let operator = match other {
                    AssignmentOperator::PlusEquals => BinaryOperator::Plus,
                    AssignmentOperator::MinusEquals => BinaryOperator::Minus,
                    AssignmentOperator::MultiplyEquals => BinaryOperator::Multiply,
                    AssignmentOperator::DivideEquals => BinaryOperator::Divide,
                    _ => BinaryOperator::Rem,
                };
                self.binary_op(operator, current, right)?
            }
        };
        if matches!(value, Value::AutomationNull) {
            value = Value::Null;
        }
        if let Some((ty, validators)) = constraint
            && let Place::Var(path) = &place
        {
            if let Some(ty) = &ty {
                value = self.convert_value(&value, ty)?;
            }
            for validator in &validators {
                self.run_validator(validator, &mut value)?;
            }
            self.assign_var(path, value.clone())?;
            self.constrain_var(&path.name, ty, validators);
            return Ok(value);
        }
        self.write_place(&place, value.clone())?;
        Ok(value)
    }

    /// The type constraint and validators written before an assignment
    /// target: `[int]$x = 1`, `[ValidateRange(1,3)][int]$x = 1`.
    #[allow(
        clippy::type_complexity,
        reason = "the constraint and its validators are returned together only here"
    )]
    /// Returns the constraint of the assignment target.
    fn constraint_of_target(
        &mut self,
        target: &ExpressionAst,
    ) -> R<Option<(Option<TypeRef>, Vec<Arc<crate::binder::Validator>>)>> {
        let mut ty: Option<TypeRef> = None;
        let mut validators = Vec::new();
        let mut current = target;
        let mut found = false;
        loop {
            match current {
                ExpressionAst::Convert(node) => {
                    if ty.is_none() {
                        ty = Some(self.resolve_type(&node.type_constraint.type_name)?);
                    }
                    found = true;
                    current = &node.child;
                }
                ExpressionAst::Attributed(node) => {
                    if let Some(validator) = self.build_validator(&node.attribute)? {
                        validators.push(Arc::new(validator));
                        found = true;
                    }
                    current = &node.child;
                }
                _ => break,
            }
        }
        if found && matches!(current, ExpressionAst::Variable(_)) {
            return Ok(Some((ty, validators)));
        }
        Ok(None)
    }

    /// Converts the value of a numeric-looking expression for
    /// `-ErrorAction`-style arguments; kept for the binder.
    pub(crate) fn int_value(&mut self, value: &Value) -> Option<i64> {
        match value {
            Value::String(_) | Value::Bool(_) | Value::Char(_) => {
                let converted = self.convert_prim(value, crate::convert::Prim::Int64).ok()?;
                int_of(&converted).map(num_traits::AsPrimitive::<i64>::as_)
            }
            other => int_of(other).map(num_traits::AsPrimitive::<i64>::as_),
        }
    }
}

/// Sink that forwards to a closure-free collector; used by expressions that
/// only need the output of a block.
pub(crate) struct ValueSink<'a>(pub(crate) &'a mut Vec<Value>);

impl Sink for ValueSink<'_> {
    /// Collects the value emitted by the stage.
    fn emit(&mut self, _ip: &mut Interp, value: Value) -> R<()> {
        self.0.push(value);
        Ok(())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
