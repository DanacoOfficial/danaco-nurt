// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::json
// Responsibility:   JSON serialization of the syntax tree in the form PowerShell's own tree takes.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! JSON serialization of the syntax tree.
//!
//! The output can be compared with the tree that PowerShell builds for the
//! same text: every node is an object whose `Type` member names the class of
//! `System.Management.Automation.Language` (`PipelineAst`, `CommandAst`) and
//! whose other members carry the properties of that class under their .NET
//! names, in the order of the table in the crate README. Positions are not
//! part of the output.
//!
//! The document has two members:
//!
//! * `Ast`: the tree, rooted in a `ScriptBlockAst`;
//! * `Errors`: the `ErrorId` of every parse error, in source order.
//!
//! Conventions: a missing node is `null`; a list is an array, empty when
//! there is no element; an enumeration value is the name of the member (for
//! example `Ieq`, `BareWord`, `Ampersand`); `System.Type` values are the
//! type name text (`int`, `System.Collections.Generic.List[string]`); a
//! variable is its `UserPath`; pairs of hashtables, `if` clauses and `switch`
//! clauses are objects with the members `Item1` and `Item2`, as the tuples of
//! PowerShell are. Numbers keep their literal value; the .NET type of a
//! constant is in `StaticType`.
//!
//! A reader that compares two documents must treat them as data: member
//! order and white space carry no meaning, and numbers are equal when they
//! have the same value.

use crate::ast::{
    AttributeAst, AttributeBaseAst, CommandBaseAst, CommandElementAst, ExpandablePart,
    ExpressionAst, InvocationOperator, MemberAst, NamedAttributeArgumentAst, NamedBlockAst,
    ParameterAst, PipelineAst, PipelineBaseAst, RedirectionAst, ScriptBlockAst, StatementAst,
    StatementBlockAst, SwitchFlags, TypeConstraintAst, UsingStatementAst, VariableExpressionAst,
};
use crate::literal::Constant;
use crate::script::ParsedScript;

enum J {
    Null,
    Bool(bool),
    Raw(String),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(&'static str, J)>),
}

/// Creates the JSON node of the kind with the fields.
fn node(kind: &'static str, mut fields: Vec<(&'static str, J)>) -> J {
    let mut members = vec![("Type", J::Str(kind.to_owned()))];
    members.append(&mut fields);
    J::Obj(members)
}

/// Creates a JSON string value.
fn text(value: impl Into<String>) -> J {
    J::Str(value.into())
}

/// Converts the items into a JSON array.
fn list<T>(items: &[T], convert: impl Fn(&T) -> J) -> J {
    J::Arr(items.iter().map(convert).collect())
}

/// Converts the optional value into JSON, using null when it is absent.
fn optional<T>(value: &Option<T>, convert: impl Fn(&T) -> J) -> J {
    match value {
        Some(inner) => convert(inner),
        None => J::Null,
    }
}

/// Creates the JSON object of a pair.
fn pair(first: J, second: J) -> J {
    J::Obj(vec![("Item1", first), ("Item2", second)])
}

/// Appends the JSON string literal of the value to the output.
fn render_string(out: &mut String, value: &str) {
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Renders the JSON value into the output.
fn render(out: &mut String, value: &J) {
    match value {
        J::Null => out.push_str("null"),
        J::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        J::Raw(number) => out.push_str(number),
        J::Str(content) => render_string(out, content),
        J::Arr(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                render(out, item);
            }
            out.push(']');
        }
        J::Obj(members) => {
            out.push('{');
            for (index, (name, member)) in members.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                render_string(out, name);
                out.push(':');
                render(out, member);
            }
            out.push('}');
        }
    }
}

/// Returns the name of the static type of the constant.
fn static_type(value: &Constant) -> &'static str {
    match value {
        Constant::SByte(_) => "System.SByte",
        Constant::Byte(_) => "System.Byte",
        Constant::Int16(_) => "System.Int16",
        Constant::UInt16(_) => "System.UInt16",
        Constant::Int32(_) => "System.Int32",
        Constant::UInt32(_) => "System.UInt32",
        Constant::Int64(_) => "System.Int64",
        Constant::UInt64(_) => "System.UInt64",
        Constant::Double(_) => "System.Double",
        Constant::Decimal(_) => "System.Decimal",
        Constant::BigInt(_) => "System.Numerics.BigInteger",
    }
}

/// Converts the constant into its JSON value.
fn constant_value(value: &Constant) -> J {
    match value {
        Constant::Double(number) if !number.is_finite() => text(number.to_string()),
        other => J::Raw(other.to_string()),
    }
}

/// Returns the names of the switch flags.
fn switch_flags(flags: &SwitchFlags) -> String {
    let mut names = Vec::new();
    if flags.file {
        names.push("File");
    }
    if flags.regex {
        names.push("Regex");
    }
    if flags.wildcard {
        names.push("Wildcard");
    }
    if flags.exact {
        names.push("Exact");
    }
    if flags.case_sensitive {
        names.push("CaseSensitive");
    }
    if flags.parallel {
        names.push("Parallel");
    }
    if names.is_empty() {
        "None".to_owned()
    } else {
        names.join(", ")
    }
}

/// Converts the variable expression into JSON.
fn variable(node_value: &VariableExpressionAst) -> J {
    node(
        "VariableExpressionAst",
        vec![
            (
                "VariablePath",
                text(node_value.variable_path.user_path.clone()),
            ),
            ("Splatted", J::Bool(node_value.splatted)),
        ],
    )
}

/// Converts the type constraint into JSON.
fn type_constraint(value: &TypeConstraintAst) -> J {
    node(
        "TypeConstraintAst",
        vec![("TypeName", text(value.type_name.full_name()))],
    )
}

/// Converts the attribute into JSON.
fn attribute(value: &AttributeAst) -> J {
    node(
        "AttributeAst",
        vec![
            ("TypeName", text(value.type_name.full_name())),
            (
                "PositionalArguments",
                list(&value.positional_arguments, expression),
            ),
            (
                "NamedArguments",
                list(&value.named_arguments, named_argument),
            ),
        ],
    )
}

/// Converts the named attribute argument into JSON.
fn named_argument(value: &NamedAttributeArgumentAst) -> J {
    node(
        "NamedAttributeArgumentAst",
        vec![
            ("ArgumentName", text(value.argument_name.clone())),
            ("Argument", expression(&value.argument)),
            ("ExpressionOmitted", J::Bool(value.expression_omitted)),
        ],
    )
}

/// Converts the attribute base into JSON.
fn attribute_base(value: &AttributeBaseAst) -> J {
    match value {
        AttributeBaseAst::Attribute(inner) => attribute(inner),
        AttributeBaseAst::TypeConstraint(inner) => type_constraint(inner),
    }
}

/// Converts the parameter into JSON.
fn parameter(value: &ParameterAst) -> J {
    node(
        "ParameterAst",
        vec![
            ("Name", variable(&value.name)),
            ("Attributes", list(&value.attributes, attribute_base)),
            ("DefaultValue", optional(&value.default_value, expression)),
        ],
    )
}

/// Converts the named block into JSON.
fn named_block(value: &NamedBlockAst) -> J {
    node(
        "NamedBlockAst",
        vec![
            (
                "BlockKind",
                text(match value.kind {
                    crate::ast::BlockKind::DynamicParam => "Dynamicparam",
                    crate::ast::BlockKind::Begin => "Begin",
                    crate::ast::BlockKind::Process => "Process",
                    crate::ast::BlockKind::End => "End",
                    crate::ast::BlockKind::Clean => "Clean",
                }),
            ),
            ("Unnamed", J::Bool(value.unnamed)),
            ("Statements", list(&value.statements, statement)),
            ("Traps", list(&value.traps, trap_statement)),
        ],
    )
}

/// Converts the trap statement into JSON.
fn trap_statement(value: &crate::ast::TrapStatementAst) -> J {
    node(
        "TrapStatementAst",
        vec![
            ("TrapType", optional(&value.trap_type, type_constraint)),
            ("Body", statement_block(&value.body)),
        ],
    )
}

/// Converts the script block into JSON.
fn script_block(value: &ScriptBlockAst) -> J {
    node(
        "ScriptBlockAst",
        vec![
            (
                "UsingStatements",
                list(&value.using_statements, using_statement),
            ),
            (
                "ParamBlock",
                optional(&value.param_block, |block| {
                    node(
                        "ParamBlockAst",
                        vec![
                            ("Attributes", list(&block.attributes, attribute)),
                            ("Parameters", list(&block.parameters, parameter)),
                        ],
                    )
                }),
            ),
            (
                "DynamicParamBlock",
                optional(&value.dynamic_param_block, named_block),
            ),
            ("BeginBlock", optional(&value.begin_block, named_block)),
            ("ProcessBlock", optional(&value.process_block, named_block)),
            ("EndBlock", optional(&value.end_block, named_block)),
            ("CleanBlock", optional(&value.clean_block, named_block)),
        ],
    )
}

/// Converts the statement block into JSON.
fn statement_block(value: &StatementBlockAst) -> J {
    node(
        "StatementBlockAst",
        vec![
            ("Statements", list(&value.statements, statement)),
            ("Traps", list(&value.traps, trap_statement)),
        ],
    )
}

/// Converts the using statement into JSON.
fn using_statement(value: &UsingStatementAst) -> J {
    node(
        "UsingStatementAst",
        vec![
            ("UsingStatementKind", text(format!("{:?}", value.kind))),
            (
                "Name",
                optional(&value.name, |name| {
                    expression(&ExpressionAst::StringConstant(name.clone()))
                }),
            ),
            (
                "Alias",
                optional(&value.alias, |name| {
                    expression(&ExpressionAst::StringConstant(name.clone()))
                }),
            ),
            (
                "ModuleSpecification",
                optional(&value.module_specification, |table| {
                    expression(&ExpressionAst::Hashtable(table.clone()))
                }),
            ),
        ],
    )
}

/// Converts the redirection into JSON.
fn redirection(value: &RedirectionAst) -> J {
    match value {
        RedirectionAst::File(inner) => node(
            "FileRedirectionAst",
            vec![
                ("FromStream", text(format!("{:?}", inner.from_stream))),
                ("Location", expression(&inner.location)),
                ("Append", J::Bool(inner.append)),
            ],
        ),
        RedirectionAst::Merging(inner) => node(
            "MergingRedirectionAst",
            vec![
                ("FromStream", text(format!("{:?}", inner.from_stream))),
                ("ToStream", text(format!("{:?}", inner.to_stream))),
            ],
        ),
    }
}

/// Converts the command element into JSON.
fn command_element(value: &CommandElementAst) -> J {
    match value {
        CommandElementAst::Parameter(inner) => node(
            "CommandParameterAst",
            vec![
                ("ParameterName", text(inner.parameter_name.clone())),
                (
                    "Argument",
                    match &inner.argument {
                        Some(argument) => expression(argument),
                        None => J::Null,
                    },
                ),
            ],
        ),
        CommandElementAst::Expression(inner) => expression(inner),
    }
}

/// Converts the command base into JSON.
fn command_base(value: &CommandBaseAst) -> J {
    match value {
        CommandBaseAst::Command(inner) => node(
            "CommandAst",
            vec![
                (
                    "CommandElements",
                    list(&inner.command_elements, command_element),
                ),
                (
                    "InvocationOperator",
                    text(match inner.invocation_operator {
                        None => "Unknown",
                        Some(InvocationOperator::Ampersand) => "Ampersand",
                        Some(InvocationOperator::Dot) => "Dot",
                    }),
                ),
                ("Redirections", list(&inner.redirections, redirection)),
            ],
        ),
        CommandBaseAst::Expression(inner) => node(
            "CommandExpressionAst",
            vec![
                ("Expression", expression(&inner.expression)),
                ("Redirections", list(&inner.redirections, redirection)),
            ],
        ),
    }
}

/// Converts the pipeline into JSON.
fn pipeline(value: &PipelineAst) -> J {
    node(
        "PipelineAst",
        vec![
            (
                "PipelineElements",
                list(&value.pipeline_elements, command_base),
            ),
            ("Background", J::Bool(value.background)),
        ],
    )
}

/// Converts the pipeline base into JSON.
fn pipeline_base(value: &PipelineBaseAst) -> J {
    match value {
        PipelineBaseAst::Pipeline(inner) => pipeline(inner),
        PipelineBaseAst::Chain(inner) => node(
            "PipelineChainAst",
            vec![
                ("LhsPipelineChain", pipeline_base(&inner.lhs_pipeline_chain)),
                ("RhsPipeline", pipeline(&inner.rhs_pipeline)),
                ("Operator", text(format!("{:?}", inner.operator))),
                ("Background", J::Bool(inner.background)),
            ],
        ),
        PipelineBaseAst::Assignment(inner) => node(
            "AssignmentStatementAst",
            vec![
                ("Left", expression(&inner.left)),
                ("Operator", text(format!("{:?}", inner.operator))),
                ("Right", statement(&inner.right)),
            ],
        ),
        PipelineBaseAst::Error(inner) => node(
            "ErrorStatementAst",
            vec![("NestedAst", list(&inner.nested, statement))],
        ),
    }
}

/// Converts the member into JSON.
fn member(value: &MemberAst) -> J {
    match value {
        MemberAst::Property(inner) => node(
            "PropertyMemberAst",
            vec![
                ("Name", text(inner.name.clone())),
                ("Attributes", list(&inner.attributes, attribute)),
                (
                    "PropertyType",
                    optional(&inner.property_type, type_constraint),
                ),
                ("InitialValue", optional(&inner.initial_value, expression)),
                ("IsHidden", J::Bool(inner.modifiers.is_hidden)),
                ("IsStatic", J::Bool(inner.modifiers.is_static)),
            ],
        ),
        MemberAst::Function(inner) => node(
            "FunctionMemberAst",
            vec![
                ("Name", text(inner.name.clone())),
                ("ReturnType", optional(&inner.return_type, type_constraint)),
                ("Attributes", list(&inner.attributes, attribute)),
                ("Parameters", list(&inner.parameters, parameter)),
                ("Body", script_block(&inner.body)),
                ("IsConstructor", J::Bool(inner.is_constructor)),
                ("IsHidden", J::Bool(inner.modifiers.is_hidden)),
                ("IsStatic", J::Bool(inner.modifiers.is_static)),
            ],
        ),
    }
}

/// Converts the optional label into JSON.
fn labeled(label: &Option<String>) -> J {
    match label {
        Some(name) => text(name.clone()),
        None => J::Null,
    }
}

/// Converts the statement into JSON.
fn statement(value: &StatementAst) -> J {
    match value {
        StatementAst::Pipeline(inner) => pipeline_base(inner),
        StatementAst::If(inner) => node(
            "IfStatementAst",
            vec![
                (
                    "Clauses",
                    list(&inner.clauses, |(condition, body)| {
                        pair(pipeline_base(condition), statement_block(body))
                    }),
                ),
                ("ElseClause", optional(&inner.else_clause, statement_block)),
            ],
        ),
        StatementAst::Switch(inner) => node(
            "SwitchStatementAst",
            vec![
                ("Label", labeled(&inner.label)),
                ("Condition", pipeline_base(&inner.condition)),
                ("Flags", text(switch_flags(&inner.flags))),
                (
                    "Clauses",
                    list(&inner.clauses, |(test, body)| {
                        pair(expression(test), statement_block(body))
                    }),
                ),
                ("Default", optional(&inner.default, statement_block)),
            ],
        ),
        StatementAst::For(inner) => node(
            "ForStatementAst",
            vec![
                ("Label", labeled(&inner.label)),
                ("Initializer", optional(&inner.initializer, pipeline_base)),
                ("Condition", optional(&inner.condition, pipeline_base)),
                ("Iterator", optional(&inner.iterator, pipeline_base)),
                ("Body", statement_block(&inner.body)),
            ],
        ),
        StatementAst::ForEach(inner) => node(
            "ForEachStatementAst",
            vec![
                ("Label", labeled(&inner.label)),
                ("Variable", variable(&inner.variable)),
                (
                    "Flags",
                    text(if inner.parallel { "Parallel" } else { "None" }),
                ),
                ("ThrottleLimit", optional(&inner.throttle_limit, expression)),
                ("Condition", pipeline_base(&inner.condition)),
                ("Body", statement_block(&inner.body)),
            ],
        ),
        StatementAst::While(inner) => node(
            "WhileStatementAst",
            vec![
                ("Label", labeled(&inner.label)),
                ("Condition", pipeline_base(&inner.condition)),
                ("Body", statement_block(&inner.body)),
            ],
        ),
        StatementAst::DoWhile(inner) => node(
            "DoWhileStatementAst",
            vec![
                ("Label", labeled(&inner.label)),
                ("Condition", pipeline_base(&inner.condition)),
                ("Body", statement_block(&inner.body)),
            ],
        ),
        StatementAst::DoUntil(inner) => node(
            "DoUntilStatementAst",
            vec![
                ("Label", labeled(&inner.label)),
                ("Condition", pipeline_base(&inner.condition)),
                ("Body", statement_block(&inner.body)),
            ],
        ),
        StatementAst::Try(inner) => node(
            "TryStatementAst",
            vec![
                ("Body", statement_block(&inner.body)),
                (
                    "CatchClauses",
                    list(&inner.catch_clauses, |clause| {
                        node(
                            "CatchClauseAst",
                            vec![
                                ("CatchTypes", list(&clause.catch_types, type_constraint)),
                                ("IsCatchAll", J::Bool(clause.catch_types.is_empty())),
                                ("Body", statement_block(&clause.body)),
                            ],
                        )
                    }),
                ),
                ("Finally", optional(&inner.finally, statement_block)),
            ],
        ),
        StatementAst::Trap(inner) => trap_statement(inner),
        StatementAst::Break(inner) => node(
            "BreakStatementAst",
            vec![("Label", optional(&inner.label, expression))],
        ),
        StatementAst::Continue(inner) => node(
            "ContinueStatementAst",
            vec![("Label", optional(&inner.label, expression))],
        ),
        StatementAst::Return(inner) => node(
            "ReturnStatementAst",
            vec![(
                "Pipeline",
                match &inner.pipeline {
                    Some(pipeline) => pipeline_base(pipeline),
                    None => J::Null,
                },
            )],
        ),
        StatementAst::Exit(inner) => node(
            "ExitStatementAst",
            vec![(
                "Pipeline",
                match &inner.pipeline {
                    Some(pipeline) => pipeline_base(pipeline),
                    None => J::Null,
                },
            )],
        ),
        StatementAst::Throw(inner) => node(
            "ThrowStatementAst",
            vec![
                (
                    "Pipeline",
                    match &inner.pipeline {
                        Some(pipeline) => pipeline_base(pipeline),
                        None => J::Null,
                    },
                ),
                ("IsRethrow", J::Bool(inner.pipeline.is_none())),
            ],
        ),
        StatementAst::FunctionDefinition(inner) => node(
            "FunctionDefinitionAst",
            vec![
                ("Name", text(inner.name.clone())),
                ("IsFilter", J::Bool(inner.is_filter)),
                ("IsWorkflow", J::Bool(inner.is_workflow)),
                ("Parameters", list(&inner.parameters, parameter)),
                ("Body", script_block(&inner.body)),
            ],
        ),
        StatementAst::TypeDefinition(inner) => node(
            "TypeDefinitionAst",
            vec![
                ("Name", text(inner.name.clone())),
                ("Attributes", list(&inner.attributes, attribute)),
                ("BaseTypes", list(&inner.base_types, type_constraint)),
                ("Members", list(&inner.members, member)),
                (
                    "IsClass",
                    J::Bool(inner.kind == crate::ast::TypeDefinitionKind::Class),
                ),
                (
                    "IsEnum",
                    J::Bool(inner.kind == crate::ast::TypeDefinitionKind::Enum),
                ),
                (
                    "IsInterface",
                    J::Bool(inner.kind == crate::ast::TypeDefinitionKind::Interface),
                ),
            ],
        ),
        StatementAst::Using(inner) => using_statement(inner),
        StatementAst::Data(inner) => node(
            "DataStatementAst",
            vec![
                (
                    "Variable",
                    match &inner.variable {
                        Some(name) => text(name.clone()),
                        None => J::Null,
                    },
                ),
                ("CommandsAllowed", list(&inner.commands_allowed, expression)),
                ("Body", statement_block(&inner.body)),
            ],
        ),
        StatementAst::Block(inner) => node(
            "BlockStatementAst",
            vec![
                ("Kind", text(format!("{:?}", inner.kind))),
                ("Body", statement_block(&inner.body)),
            ],
        ),
        StatementAst::Configuration(inner) => node(
            "ConfigurationDefinitionAst",
            vec![
                ("InstanceName", expression(&inner.instance_name)),
                ("Body", script_block(&inner.body)),
            ],
        ),
    }
}

/// Converts the expression into JSON.
fn expression(value: &ExpressionAst) -> J {
    match value {
        ExpressionAst::Constant(inner) => node(
            "ConstantExpressionAst",
            vec![
                ("StaticType", text(static_type(&inner.value))),
                ("Value", constant_value(&inner.value)),
            ],
        ),
        ExpressionAst::StringConstant(inner) => node(
            "StringConstantExpressionAst",
            vec![
                ("StaticType", text("System.String")),
                (
                    "StringConstantType",
                    text(format!("{:?}", inner.string_constant_type)),
                ),
                ("Value", text(inner.value.clone())),
            ],
        ),
        ExpressionAst::ExpandableString(inner) => node(
            "ExpandableStringExpressionAst",
            vec![
                (
                    "StringConstantType",
                    text(format!("{:?}", inner.string_constant_type)),
                ),
                ("Value", text(inner.value.clone())),
                (
                    "NestedExpressions",
                    J::Arr(
                        inner
                            .parts
                            .iter()
                            .filter_map(|part| match part {
                                ExpandablePart::Expression(nested) => Some(expression(nested)),
                                ExpandablePart::Text(_) => None,
                            })
                            .collect(),
                    ),
                ),
            ],
        ),
        ExpressionAst::Variable(inner) => variable(inner),
        ExpressionAst::Type(inner) => node(
            "TypeExpressionAst",
            vec![("TypeName", text(inner.type_name.full_name()))],
        ),
        ExpressionAst::Convert(inner) => node(
            "ConvertExpressionAst",
            vec![
                ("TypeConstraint", type_constraint(&inner.type_constraint)),
                ("Child", expression(&inner.child)),
            ],
        ),
        ExpressionAst::Attributed(inner) => node(
            "AttributedExpressionAst",
            vec![
                ("Attribute", attribute(&inner.attribute)),
                ("Child", expression(&inner.child)),
            ],
        ),
        ExpressionAst::Binary(inner) => node(
            "BinaryExpressionAst",
            vec![
                ("Operator", text(format!("{:?}", inner.operator))),
                ("Left", expression(&inner.left)),
                ("Right", expression(&inner.right)),
            ],
        ),
        ExpressionAst::Unary(inner) => node(
            "UnaryExpressionAst",
            vec![
                ("TokenKind", text(format!("{:?}", inner.operator))),
                ("Child", expression(&inner.child)),
            ],
        ),
        ExpressionAst::Ternary(inner) => node(
            "TernaryExpressionAst",
            vec![
                ("Condition", expression(&inner.condition)),
                ("IfTrue", expression(&inner.if_true)),
                ("IfFalse", expression(&inner.if_false)),
            ],
        ),
        ExpressionAst::Member(inner) => node(
            "MemberExpressionAst",
            vec![
                ("Expression", expression(&inner.expression)),
                ("Member", expression(&inner.member)),
                ("Static", J::Bool(inner.is_static)),
                ("NullConditional", J::Bool(inner.null_conditional)),
            ],
        ),
        ExpressionAst::InvokeMember(inner) => node(
            "InvokeMemberExpressionAst",
            vec![
                ("Expression", expression(&inner.expression)),
                ("Member", expression(&inner.member)),
                ("Arguments", list(&inner.arguments, expression)),
                (
                    "GenericTypeArguments",
                    list(&inner.generic_type_arguments, |name| text(name.full_name())),
                ),
                ("Static", J::Bool(inner.is_static)),
                ("NullConditional", J::Bool(inner.null_conditional)),
            ],
        ),
        ExpressionAst::Index(inner) => node(
            "IndexExpressionAst",
            vec![
                ("Target", expression(&inner.target)),
                ("Index", expression(&inner.index)),
                ("NullConditional", J::Bool(inner.null_conditional)),
            ],
        ),
        ExpressionAst::Array(inner) => node(
            "ArrayExpressionAst",
            vec![("SubExpression", statement_block(&inner.sub_expression))],
        ),
        ExpressionAst::ArrayLiteral(inner) => node(
            "ArrayLiteralAst",
            vec![("Elements", list(&inner.elements, expression))],
        ),
        ExpressionAst::Hashtable(inner) => node(
            "HashtableAst",
            vec![(
                "KeyValuePairs",
                list(&inner.key_value_pairs, |(key, entry)| {
                    pair(expression(key), statement(entry))
                }),
            )],
        ),
        ExpressionAst::ScriptBlock(inner) => node(
            "ScriptBlockExpressionAst",
            vec![("ScriptBlock", script_block(&inner.script_block))],
        ),
        ExpressionAst::Paren(inner) => node(
            "ParenExpressionAst",
            vec![("Pipeline", pipeline_base(&inner.pipeline))],
        ),
        ExpressionAst::SubExpression(inner) => node(
            "SubExpressionAst",
            vec![("SubExpression", statement_block(&inner.sub_expression))],
        ),
        ExpressionAst::Using(inner) => node(
            "UsingExpressionAst",
            vec![("SubExpression", expression(&inner.sub_expression))],
        ),
        ExpressionAst::Error(inner) => node(
            "ErrorExpressionAst",
            vec![("NestedAst", list(&inner.nested, expression))],
        ),
    }
}

/// Serializes the tree and the error identifiers of `script` to JSON, in
/// the form described in the module documentation.
#[must_use]
pub fn ast_to_json(script: &ParsedScript) -> String {
    let document = J::Obj(vec![
        ("Ast", script_block(&script.ast)),
        (
            "Errors",
            J::Arr(
                script
                    .errors
                    .iter()
                    .map(|error| text(error.id.clone()))
                    .collect(),
            ),
        ),
    ]);
    let mut out = String::new();
    render(&mut out, &document);
    out
}

#[cfg(test)]
mod tests {
    use super::ast_to_json;
    use crate::parser::parse_input;

    /// Covers the case: empty script has an unnamed end block.
    #[test]
    fn empty_script_has_an_unnamed_end_block() {
        let json = ast_to_json(&parse_input(""));
        assert!(json.starts_with("{\"Ast\":{\"Type\":\"ScriptBlockAst\""));
        assert!(json.contains(
            "\"EndBlock\":{\"Type\":\"NamedBlockAst\",\"BlockKind\":\"End\",\"Unnamed\":true,\"Statements\":[],\"Traps\":[]}"
        ));
        assert!(json.ends_with("\"Errors\":[]}"));
    }

    /// Covers the case: constants carry their type.
    #[test]
    fn constants_carry_their_type() {
        let json = ast_to_json(&parse_input("42"));
        assert!(json.contains(
            "{\"Type\":\"ConstantExpressionAst\",\"StaticType\":\"System.Int32\",\"Value\":42}"
        ));
    }

    /// Covers the case: strings are escaped.
    #[test]
    fn strings_are_escaped() {
        let json = ast_to_json(&parse_input("'a\"b'"));
        assert!(json.contains("\"Value\":\"a\\\"b\""));
    }

    /// Covers the case: errors are listed by identifier.
    #[test]
    fn errors_are_listed_by_identifier() {
        let json = ast_to_json(&parse_input("if ($x) {"));
        assert!(json.contains("\"Errors\":[\"MissingEndCurlyBrace\"]"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
