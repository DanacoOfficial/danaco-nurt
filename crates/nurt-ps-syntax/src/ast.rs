// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::ast
// Responsibility:   Syntax tree of a PowerShell 7 script.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Syntax tree of a PowerShell 7 script.
//!
//! Every node type carries the name of its counterpart in
//! `System.Management.Automation.Language` (`PipelineAst`, `CommandAst`,
//! `BinaryExpressionAst`), so that a tree serialized to JSON can be compared
//! with the tree PowerShell produces for the same script. Abstract classes of
//! PowerShell become enums: `StatementAst`, `PipelineBaseAst`,
//! `CommandBaseAst`, `CommandElementAst`, `ExpressionAst`,
//! `AttributeBaseAst`, `RedirectionAst` and `MemberAst`.
//!
//! Script block bodies are shared through [`Arc`] so that the runtime can
//! keep a script block value (`{ … }`, a function body, a class method)
//! without copying the subtree.

use std::sync::Arc;

pub use crate::literal::{Constant, ScopeQualifier, VariablePath};
pub use crate::position::Span;
pub use crate::token::RedirectionStream;

/// A type name as written in `[…]`: `int`, `System.IO.File`,
/// `System.Collections.Generic.List[string]`, `int[]`, `string[,]`.
#[derive(Clone, Debug, PartialEq)]
pub enum TypeName {
    /// A simple name, optionally qualified by an assembly name after a comma.
    Simple {
        /// Extent of the name.
        span: Span,
        /// Name as written, for example `System.IO.File` or `int`.
        name: String,
        /// Assembly name after a comma, as written.
        assembly: Option<String>,
    },
    /// A generic type with arguments: `List[string]`, `Dictionary[string,int]`.
    Generic {
        /// Extent of the whole name.
        span: Span,
        /// The generic type definition without arguments.
        base: Box<TypeName>,
        /// Type arguments in order.
        arguments: Vec<TypeName>,
    },
    /// An array type: `int[]` (rank 1), `string[,]` (rank 2).
    Array {
        /// Extent of the whole name.
        span: Span,
        /// Element type.
        element: Box<TypeName>,
        /// Number of dimensions.
        rank: u32,
    },
}

impl TypeName {
    /// Extent of the type name.
    #[must_use]
    pub fn span(&self) -> Span {
        match self {
            TypeName::Simple { span, .. }
            | TypeName::Generic { span, .. }
            | TypeName::Array { span, .. } => *span,
        }
    }

    /// The name in the form PowerShell shows in `TypeName.FullName`:
    /// `List[string]`, `int[]`, `string[,]`.
    #[must_use]
    pub fn full_name(&self) -> String {
        match self {
            TypeName::Simple { name, .. } => name.clone(),
            TypeName::Generic {
                base, arguments, ..
            } => {
                let arguments: Vec<String> = arguments.iter().map(TypeName::full_name).collect();
                format!("{}[{}]", base.full_name(), arguments.join(","))
            }
            TypeName::Array { element, rank, .. } => {
                let commas = ",".repeat(rank.saturating_sub(1) as usize);
                format!("{}[{commas}]", element.full_name())
            }
        }
    }
}

/// Root of a parsed script, a function body or a `{ … }` literal:
/// `ScriptBlockAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptBlockAst {
    /// Extent of the script block, braces included for a literal.
    pub span: Span,
    /// `using` statements at the top of a script.
    pub using_statements: Vec<UsingStatementAst>,
    /// Attributes before `param`, such as `[CmdletBinding()]`.
    pub attributes: Vec<AttributeAst>,
    /// The `param( … )` block.
    pub param_block: Option<ParamBlockAst>,
    /// The `dynamicparam { … }` block.
    pub dynamic_param_block: Option<NamedBlockAst>,
    /// The `begin { … }` block.
    pub begin_block: Option<NamedBlockAst>,
    /// The `process { … }` block.
    pub process_block: Option<NamedBlockAst>,
    /// The `end { … }` block, or the statements of a script block without
    /// named blocks (then [`NamedBlockAst::unnamed`] is `true`).
    pub end_block: Option<NamedBlockAst>,
    /// The `clean { … }` block (PowerShell 7.3 and later).
    pub clean_block: Option<NamedBlockAst>,
    /// Requirements from `#requires` comments.
    pub script_requirements: Option<ScriptRequirements>,
}

/// Requirements declared with `#requires` comments.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptRequirements {
    /// `#requires -Version N.N`, as written.
    pub required_version: Option<String>,
    /// `#requires -PSEdition Core|Desktop`.
    pub required_ps_editions: Vec<String>,
    /// `#requires -Modules …`: module names, or module specifications
    /// written as hashtables (`@{ModuleName='x';ModuleVersion='1.0'}`) kept
    /// as text.
    pub required_modules: Vec<String>,
    /// `#requires -RunAsAdministrator`.
    pub is_elevation_required: bool,
    /// `#requires -Assembly …` (rejected at run time).
    pub required_assemblies: Vec<String>,
}

/// Kind of a named block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockKind {
    /// `dynamicparam`.
    DynamicParam,
    /// `begin`.
    Begin,
    /// `process`.
    Process,
    /// `end`, also the unnamed block of a script.
    End,
    /// `clean`.
    Clean,
}

/// A `begin`, `process`, `end`, `clean` or `dynamicparam` block:
/// `NamedBlockAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedBlockAst {
    /// Extent of the block.
    pub span: Span,
    /// Kind of the block.
    pub kind: BlockKind,
    /// Whether the block has no keyword (the statements of a script block
    /// without named blocks).
    pub unnamed: bool,
    /// Statements in order, without `trap` statements.
    pub statements: Vec<StatementAst>,
    /// `trap` statements of the block.
    pub traps: Vec<TrapStatementAst>,
}

/// The `param( … )` block: `ParamBlockAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamBlockAst {
    /// Extent of the block.
    pub span: Span,
    /// Attributes written before `param`, such as `[CmdletBinding()]`.
    pub attributes: Vec<AttributeAst>,
    /// Parameters in order.
    pub parameters: Vec<ParameterAst>,
}

/// One parameter of a `param` block or of a function written with
/// parentheses: `ParameterAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParameterAst {
    /// Extent of the parameter, attributes included.
    pub span: Span,
    /// Variable of the parameter (`$Path`).
    pub name: VariableExpressionAst,
    /// Attributes and type constraints in source order, such as
    /// `[Parameter(Mandatory)]` and `[string]`.
    pub attributes: Vec<AttributeBaseAst>,
    /// Default value after `=`.
    pub default_value: Option<ExpressionAst>,
}

/// An attribute or a type constraint: `AttributeBaseAst`.
#[derive(Clone, Debug, PartialEq)]
pub enum AttributeBaseAst {
    /// An attribute with arguments: `[Parameter(Mandatory)]`.
    Attribute(AttributeAst),
    /// A type constraint: `[string]`.
    TypeConstraint(TypeConstraintAst),
}

impl AttributeBaseAst {
    /// Extent of the attribute.
    #[must_use]
    pub fn span(&self) -> Span {
        match self {
            AttributeBaseAst::Attribute(node) => node.span,
            AttributeBaseAst::TypeConstraint(node) => node.span,
        }
    }

    /// Type name of the attribute.
    #[must_use]
    pub fn type_name(&self) -> &TypeName {
        match self {
            AttributeBaseAst::Attribute(node) => &node.type_name,
            AttributeBaseAst::TypeConstraint(node) => &node.type_name,
        }
    }
}

/// An attribute with an argument list: `AttributeAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct AttributeAst {
    /// Extent of the attribute, brackets included.
    pub span: Span,
    /// Attribute type name as written (`Parameter`, `ValidateSet`).
    pub type_name: TypeName,
    /// Positional arguments.
    pub positional_arguments: Vec<ExpressionAst>,
    /// Named arguments (`Mandatory`, `Position = 0`).
    pub named_arguments: Vec<NamedAttributeArgumentAst>,
}

/// A named attribute argument: `NamedAttributeArgumentAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedAttributeArgumentAst {
    /// Extent of the argument.
    pub span: Span,
    /// Argument name as written.
    pub argument_name: String,
    /// Argument value; `$true` when the value was omitted.
    pub argument: ExpressionAst,
    /// Whether the value was omitted (`[Parameter(Mandatory)]`).
    pub expression_omitted: bool,
}

/// A type constraint: `TypeConstraintAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeConstraintAst {
    /// Extent of the constraint, brackets included.
    pub span: Span,
    /// Constrained type.
    pub type_name: TypeName,
}

/// A statement: the subclasses of `StatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub enum StatementAst {
    /// A pipeline, a pipeline chain, an assignment or an error.
    Pipeline(PipelineBaseAst),
    /// `if`.
    If(IfStatementAst),
    /// `switch`.
    Switch(SwitchStatementAst),
    /// `for`.
    For(ForStatementAst),
    /// `foreach`.
    ForEach(ForEachStatementAst),
    /// `while`.
    While(WhileStatementAst),
    /// `do { } while ( )`.
    DoWhile(DoWhileStatementAst),
    /// `do { } until ( )`.
    DoUntil(DoUntilStatementAst),
    /// `try`.
    Try(TryStatementAst),
    /// `trap` inside a statement list where PowerShell keeps it in order;
    /// the parser normally moves traps to [`NamedBlockAst::traps`] and
    /// [`StatementBlockAst::traps`].
    Trap(TrapStatementAst),
    /// `break`.
    Break(BreakStatementAst),
    /// `continue`.
    Continue(ContinueStatementAst),
    /// `return`.
    Return(ReturnStatementAst),
    /// `exit`.
    Exit(ExitStatementAst),
    /// `throw`.
    Throw(ThrowStatementAst),
    /// `function` and `filter`.
    FunctionDefinition(FunctionDefinitionAst),
    /// `class`, `enum` and `interface`.
    TypeDefinition(TypeDefinitionAst),
    /// `using` after the start of a script (an error in PowerShell, kept for
    /// reporting).
    Using(UsingStatementAst),
    /// `data { … }`.
    Data(DataStatementAst),
    /// `parallel`, `sequence` or `InlineScript` with its statement block
    /// (workflow only).
    Block(BlockStatementAst),
    /// `configuration` (desired state configuration).
    Configuration(ConfigurationDefinitionAst),
}

impl StatementAst {
    /// Extent of the statement.
    #[must_use]
    pub fn span(&self) -> Span {
        match self {
            StatementAst::Pipeline(node) => node.span(),
            StatementAst::If(node) => node.span,
            StatementAst::Switch(node) => node.span,
            StatementAst::For(node) => node.span,
            StatementAst::ForEach(node) => node.span,
            StatementAst::While(node) => node.span,
            StatementAst::DoWhile(node) => node.span,
            StatementAst::DoUntil(node) => node.span,
            StatementAst::Try(node) => node.span,
            StatementAst::Trap(node) => node.span,
            StatementAst::Break(node) => node.span,
            StatementAst::Continue(node) => node.span,
            StatementAst::Return(node) => node.span,
            StatementAst::Exit(node) => node.span,
            StatementAst::Throw(node) => node.span,
            StatementAst::FunctionDefinition(node) => node.span,
            StatementAst::TypeDefinition(node) => node.span,
            StatementAst::Using(node) => node.span,
            StatementAst::Data(node) => node.span,
            StatementAst::Block(node) => node.span,
            StatementAst::Configuration(node) => node.span,
        }
    }
}

/// Statements that produce a value: the subclasses of `PipelineBaseAst`.
#[derive(Clone, Debug, PartialEq)]
pub enum PipelineBaseAst {
    /// `a | b | c`.
    Pipeline(PipelineAst),
    /// `a && b || c`.
    Chain(PipelineChainAst),
    /// `$x = …`.
    Assignment(AssignmentStatementAst),
    /// A statement that could not be parsed.
    Error(ErrorStatementAst),
}

impl PipelineBaseAst {
    /// Extent of the statement.
    #[must_use]
    pub fn span(&self) -> Span {
        match self {
            PipelineBaseAst::Pipeline(node) => node.span,
            PipelineBaseAst::Chain(node) => node.span,
            PipelineBaseAst::Assignment(node) => node.span,
            PipelineBaseAst::Error(node) => node.span,
        }
    }
}

/// A pipeline: `PipelineAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct PipelineAst {
    /// Extent of the pipeline.
    pub span: Span,
    /// Elements in order; an expression can only be the first element.
    pub pipeline_elements: Vec<CommandBaseAst>,
    /// Whether the pipeline ends with `&` (run as a background job).
    pub background: bool,
}

/// Operator of a pipeline chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChainOperator {
    /// `&&`.
    AndAnd,
    /// `||`.
    OrOr,
}

/// A pipeline chain `a && b`, `a || b`: `PipelineChainAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct PipelineChainAst {
    /// Extent of the chain.
    pub span: Span,
    /// Left side: a pipeline or a shorter chain.
    pub lhs_pipeline_chain: Box<PipelineBaseAst>,
    /// Right side.
    pub rhs_pipeline: PipelineAst,
    /// Operator between the sides.
    pub operator: ChainOperator,
    /// Whether the chain ends with `&`.
    pub background: bool,
}

/// Assignment operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AssignmentOperator {
    /// `=`.
    Equals,
    /// `+=`.
    PlusEquals,
    /// `-=`.
    MinusEquals,
    /// `*=`.
    MultiplyEquals,
    /// `/=`.
    DivideEquals,
    /// `%=`.
    RemainderEquals,
    /// `??=`.
    QuestionQuestionEquals,
}

/// An assignment: `AssignmentStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct AssignmentStatementAst {
    /// Extent of the assignment.
    pub span: Span,
    /// Target: a variable, a member, an index, an array literal of targets
    /// (`$a, $b = 1, 2`) or a converted variable (`[int]$x = 1`).
    pub left: ExpressionAst,
    /// Operator.
    pub operator: AssignmentOperator,
    /// Value: any statement (`$x = if ($c) { 1 } else { 2 }`).
    pub right: Box<StatementAst>,
}

/// A pipeline element: `CommandBaseAst`.
#[derive(Clone, Debug, PartialEq)]
pub enum CommandBaseAst {
    /// A command invocation.
    Command(CommandAst),
    /// An expression used as a pipeline element.
    Expression(CommandExpressionAst),
}

impl CommandBaseAst {
    /// Extent of the element.
    #[must_use]
    pub fn span(&self) -> Span {
        match self {
            CommandBaseAst::Command(node) => node.span,
            CommandBaseAst::Expression(node) => node.span,
        }
    }

    /// Redirections of the element.
    #[must_use]
    pub fn redirections(&self) -> &[RedirectionAst] {
        match self {
            CommandBaseAst::Command(node) => &node.redirections,
            CommandBaseAst::Expression(node) => &node.redirections,
        }
    }
}

/// Invocation operator before a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InvocationOperator {
    /// `&`: run in a child scope.
    Ampersand,
    /// `.`: dot-source in the current scope.
    Dot,
}

/// A command invocation: `CommandAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandAst {
    /// Extent of the command, redirections included.
    pub span: Span,
    /// Command name followed by parameters and arguments. The first element
    /// is the name: a bare word (a [`StringConstantExpressionAst`] of kind
    /// [`StringConstantType::BareWord`]) or, after `&` or `.`, any
    /// expression.
    pub command_elements: Vec<CommandElementAst>,
    /// `&` or `.` before the command.
    pub invocation_operator: Option<InvocationOperator>,
    /// Redirections.
    pub redirections: Vec<RedirectionAst>,
}

impl CommandAst {
    /// The command name when it is a constant (`Get-ChildItem`, `git`), as
    /// `CommandAst.GetCommandName()` returns it.
    #[must_use]
    pub fn command_name(&self) -> Option<&str> {
        match self.command_elements.first() {
            Some(CommandElementAst::Expression(ExpressionAst::StringConstant(node))) => {
                Some(node.value.as_str())
            }
            _ => None,
        }
    }
}

/// An expression as a pipeline element: `CommandExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandExpressionAst {
    /// Extent of the element, redirections included.
    pub span: Span,
    /// The expression.
    pub expression: ExpressionAst,
    /// Redirections.
    pub redirections: Vec<RedirectionAst>,
}

/// An element of a command after its name: `CommandElementAst`.
#[derive(Clone, Debug, PartialEq)]
pub enum CommandElementAst {
    /// A parameter: `-Path`, `-Path:value`.
    Parameter(CommandParameterAst),
    /// An argument.
    Expression(ExpressionAst),
}

impl CommandElementAst {
    /// Extent of the element.
    #[must_use]
    pub fn span(&self) -> Span {
        match self {
            CommandElementAst::Parameter(node) => node.span,
            CommandElementAst::Expression(node) => node.span(),
        }
    }
}

/// A command parameter: `CommandParameterAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandParameterAst {
    /// Extent of the parameter, the argument after a colon included.
    pub span: Span,
    /// Name without the dash.
    pub parameter_name: String,
    /// Argument written after a colon: `-Recurse:$false`.
    pub argument: Option<Box<ExpressionAst>>,
}

/// A redirection: `RedirectionAst`.
#[derive(Clone, Debug, PartialEq)]
pub enum RedirectionAst {
    /// `n> file`, `n>> file`: `FileRedirectionAst`.
    File(FileRedirectionAst),
    /// `n>&1`: `MergingRedirectionAst`.
    Merging(MergingRedirectionAst),
}

/// A redirection into a file: `FileRedirectionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct FileRedirectionAst {
    /// Extent of the redirection.
    pub span: Span,
    /// Redirected stream.
    pub from_stream: RedirectionStream,
    /// File name expression.
    pub location: ExpressionAst,
    /// Whether the file is appended.
    pub append: bool,
}

/// A redirection merging a stream into another: `MergingRedirectionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct MergingRedirectionAst {
    /// Extent of the redirection.
    pub span: Span,
    /// Redirected stream.
    pub from_stream: RedirectionStream,
    /// Target stream.
    pub to_stream: RedirectionStream,
}

/// A block of statements in braces: `StatementBlockAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct StatementBlockAst {
    /// Extent of the block, braces included.
    pub span: Span,
    /// Statements in order.
    pub statements: Vec<StatementAst>,
    /// `trap` statements of the block.
    pub traps: Vec<TrapStatementAst>,
}

/// `if`, `elseif`, `else`: `IfStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct IfStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Conditions and bodies of `if` and every `elseif`, in order.
    pub clauses: Vec<(PipelineBaseAst, StatementBlockAst)>,
    /// Body of `else`.
    pub else_clause: Option<StatementBlockAst>,
}

/// Options of a `switch` statement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SwitchFlags {
    /// `-File`: the condition is a file whose lines are matched.
    pub file: bool,
    /// `-Regex`.
    pub regex: bool,
    /// `-Wildcard`.
    pub wildcard: bool,
    /// `-Exact`.
    pub exact: bool,
    /// `-CaseSensitive`.
    pub case_sensitive: bool,
    /// `-Parallel` (workflow only, rejected at run time).
    pub parallel: bool,
}

/// `switch`: `SwitchStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Loop label (`:name switch …`).
    pub label: Option<String>,
    /// Options.
    pub flags: SwitchFlags,
    /// Value or file name being switched on.
    pub condition: PipelineBaseAst,
    /// Clauses: a test (a constant, a script block or an expression) and a
    /// body.
    pub clauses: Vec<(ExpressionAst, StatementBlockAst)>,
    /// Body of `default`.
    pub default: Option<StatementBlockAst>,
}

/// `for`: `ForStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ForStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Loop label.
    pub label: Option<String>,
    /// Initializer.
    pub initializer: Option<PipelineBaseAst>,
    /// Condition; no condition loops forever.
    pub condition: Option<PipelineBaseAst>,
    /// Iterator.
    pub iterator: Option<PipelineBaseAst>,
    /// Body.
    pub body: StatementBlockAst,
}

/// `foreach`: `ForEachStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ForEachStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Loop label.
    pub label: Option<String>,
    /// Loop variable.
    pub variable: VariableExpressionAst,
    /// `-Parallel` (workflow only).
    pub parallel: bool,
    /// `-ThrottleLimit` value (workflow only).
    pub throttle_limit: Option<ExpressionAst>,
    /// Collection.
    pub condition: PipelineBaseAst,
    /// Body.
    pub body: StatementBlockAst,
}

/// `while`: `WhileStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct WhileStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Loop label.
    pub label: Option<String>,
    /// Condition.
    pub condition: PipelineBaseAst,
    /// Body.
    pub body: StatementBlockAst,
}

/// `do { } while ( )`: `DoWhileStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct DoWhileStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Loop label.
    pub label: Option<String>,
    /// Condition.
    pub condition: PipelineBaseAst,
    /// Body.
    pub body: StatementBlockAst,
}

/// `do { } until ( )`: `DoUntilStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct DoUntilStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Loop label.
    pub label: Option<String>,
    /// Condition.
    pub condition: PipelineBaseAst,
    /// Body.
    pub body: StatementBlockAst,
}

/// `try`: `TryStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct TryStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Body of `try`.
    pub body: StatementBlockAst,
    /// `catch` clauses in order.
    pub catch_clauses: Vec<CatchClauseAst>,
    /// Body of `finally`.
    pub finally: Option<StatementBlockAst>,
}

/// A `catch` clause: `CatchClauseAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct CatchClauseAst {
    /// Extent of the clause.
    pub span: Span,
    /// Caught exception types; empty catches everything.
    pub catch_types: Vec<TypeConstraintAst>,
    /// Body.
    pub body: StatementBlockAst,
}

/// `trap`: `TrapStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct TrapStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Trapped exception type; `None` traps everything.
    pub trap_type: Option<TypeConstraintAst>,
    /// Body.
    pub body: StatementBlockAst,
}

/// `break`: `BreakStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct BreakStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Label: a bare word or an expression giving the label name.
    pub label: Option<ExpressionAst>,
}

/// `continue`: `ContinueStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ContinueStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Label: a bare word or an expression giving the label name.
    pub label: Option<ExpressionAst>,
}

/// `return`: `ReturnStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ReturnStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Returned value.
    pub pipeline: Option<Box<PipelineBaseAst>>,
}

/// `exit`: `ExitStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ExitStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Exit code.
    pub pipeline: Option<Box<PipelineBaseAst>>,
}

/// `throw`: `ThrowStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ThrowStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Thrown value; `None` rethrows inside `catch`.
    pub pipeline: Option<Box<PipelineBaseAst>>,
}

/// `function` or `filter`: `FunctionDefinitionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct FunctionDefinitionAst {
    /// Extent of the definition.
    pub span: Span,
    /// Name as written; may contain a scope (`global:Name`) or a drive.
    pub name: String,
    /// Whether the keyword was `filter`.
    pub is_filter: bool,
    /// Whether the keyword was `workflow`.
    pub is_workflow: bool,
    /// Parameters written in parentheses after the name.
    pub parameters: Vec<ParameterAst>,
    /// Body.
    pub body: Arc<ScriptBlockAst>,
}

/// Kind of a type definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypeDefinitionKind {
    /// `class`.
    Class,
    /// `enum`.
    Enum,
    /// `interface` (reserved, rejected).
    Interface,
}

/// `class`, `enum`: `TypeDefinitionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeDefinitionAst {
    /// Extent of the definition.
    pub span: Span,
    /// Type name.
    pub name: String,
    /// Kind of type.
    pub kind: TypeDefinitionKind,
    /// Attributes before the keyword (`[Flags()]`).
    pub attributes: Vec<AttributeAst>,
    /// Base class and interfaces after `:`; for an enum, the underlying
    /// integer type.
    pub base_types: Vec<TypeConstraintAst>,
    /// Members in order.
    pub members: Vec<MemberAst>,
}

/// A member of a type definition: `MemberAst`.
#[derive(Clone, Debug, PartialEq)]
pub enum MemberAst {
    /// A property, or an enum value.
    Property(PropertyMemberAst),
    /// A method or a constructor.
    Function(FunctionMemberAst),
}

/// Modifiers of a class member.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MemberAttributes {
    /// `static`.
    pub is_static: bool,
    /// `hidden`.
    pub is_hidden: bool,
}

/// A property or an enum value: `PropertyMemberAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyMemberAst {
    /// Extent of the member.
    pub span: Span,
    /// Name without `$` (properties are written `$Name`, enum values
    /// `Name`).
    pub name: String,
    /// Type of the property.
    pub property_type: Option<TypeConstraintAst>,
    /// Attributes other than the type, such as `[ValidateSet()]`.
    pub attributes: Vec<AttributeAst>,
    /// Modifiers.
    pub modifiers: MemberAttributes,
    /// Initial value; for an enum value, its explicit number.
    pub initial_value: Option<ExpressionAst>,
}

/// Kind of a constructor chaining call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConstructorCallKind {
    /// `: base( … )`.
    Base,
    /// `: this( … )`.
    This,
}

/// A constructor chaining call: `: base(1)` or `: this(1)`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConstructorCallAst {
    /// Extent of the call.
    pub span: Span,
    /// Called constructor.
    pub kind: ConstructorCallKind,
    /// Arguments.
    pub arguments: Vec<ExpressionAst>,
}

/// A method or a constructor: `FunctionMemberAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct FunctionMemberAst {
    /// Extent of the member.
    pub span: Span,
    /// Name; equal to the class name for a constructor.
    pub name: String,
    /// Return type; `None` for `void` and constructors.
    pub return_type: Option<TypeConstraintAst>,
    /// Attributes before the member.
    pub attributes: Vec<AttributeAst>,
    /// Modifiers.
    pub modifiers: MemberAttributes,
    /// Parameters.
    pub parameters: Vec<ParameterAst>,
    /// Whether the member is a constructor.
    pub is_constructor: bool,
    /// `: base( … )` or `: this( … )` of a constructor.
    pub constructor_call: Option<ConstructorCallAst>,
    /// Body.
    pub body: Arc<ScriptBlockAst>,
}

/// Kind of a `using` statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UsingStatementKind {
    /// `using assembly`.
    Assembly,
    /// `using command` (reserved).
    Command,
    /// `using module`.
    Module,
    /// `using namespace`.
    Namespace,
    /// `using type` (reserved).
    Type,
}

/// `using`: `UsingStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct UsingStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Kind.
    pub kind: UsingStatementKind,
    /// Name: a namespace, a module name or path, an assembly name or path.
    pub name: Option<StringConstantExpressionAst>,
    /// Alias name in `using namespace A = B` (reserved).
    pub alias: Option<StringConstantExpressionAst>,
    /// Module specification written as a hashtable:
    /// `using module @{ModuleName='x';ModuleVersion='1.0'}`.
    pub module_specification: Option<HashtableAst>,
}

/// `data { … }`: `DataStatementAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct DataStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Variable name of `data name { … }`.
    pub variable: Option<String>,
    /// Commands allowed by `-SupportedCommand`.
    pub commands_allowed: Vec<ExpressionAst>,
    /// Body.
    pub body: StatementBlockAst,
}

/// Keyword of a block statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockStatementKind {
    /// `parallel`.
    Parallel,
    /// `sequence`.
    Sequence,
    /// `InlineScript`.
    InlineScript,
}

/// `parallel { }`, `sequence { }` or `InlineScript { }`:
/// `BlockStatementAst` (workflow only).
#[derive(Clone, Debug, PartialEq)]
pub struct BlockStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Keyword.
    pub kind: BlockStatementKind,
    /// Body.
    pub body: StatementBlockAst,
}

/// `configuration Name { … }`: `ConfigurationDefinitionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigurationDefinitionAst {
    /// Extent of the statement.
    pub span: Span,
    /// Configuration name expression.
    pub instance_name: ExpressionAst,
    /// Body as a script block.
    pub body: Arc<ScriptBlockAst>,
    /// Whether the statement is the body of the function that the runtime
    /// makes of a definition and runs when the configuration is called; the
    /// parser always sets `false`.
    pub invocation: bool,
}

/// A statement that could not be parsed: `ErrorStatementAst`. The errors
/// are in the error list of the parse result.
#[derive(Clone, Debug, PartialEq)]
pub struct ErrorStatementAst {
    /// Extent of the statement.
    pub span: Span,
    /// Parts of the statement that were parsed.
    pub nested: Vec<StatementAst>,
}

/// An expression: the subclasses of `ExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub enum ExpressionAst {
    /// A number: `ConstantExpressionAst`.
    Constant(ConstantExpressionAst),
    /// A string without expansion or a bare word: `StringConstantExpressionAst`.
    StringConstant(StringConstantExpressionAst),
    /// A string with expansion: `ExpandableStringExpressionAst`.
    ExpandableString(ExpandableStringExpressionAst),
    /// A variable: `VariableExpressionAst`.
    Variable(VariableExpressionAst),
    /// A type literal `[int]`: `TypeExpressionAst`.
    Type(TypeExpressionAst),
    /// A cast `[int]$x`: `ConvertExpressionAst`.
    Convert(ConvertExpressionAst),
    /// An attribute applied to an expression `[ValidateNotNull()]$x`:
    /// `AttributedExpressionAst`.
    Attributed(AttributedExpressionAst),
    /// A binary operation: `BinaryExpressionAst`.
    Binary(BinaryExpressionAst),
    /// A unary operation: `UnaryExpressionAst`.
    Unary(UnaryExpressionAst),
    /// `a ? b : c`: `TernaryExpressionAst`.
    Ternary(TernaryExpressionAst),
    /// Member access `$x.Name`, `[T]::Name`: `MemberExpressionAst`.
    Member(MemberExpressionAst),
    /// Method call `$x.M()`, `[T]::M()`: `InvokeMemberExpressionAst`.
    InvokeMember(InvokeMemberExpressionAst),
    /// Indexing `$x[0]`: `IndexExpressionAst`.
    Index(IndexExpressionAst),
    /// `@( … )`: `ArrayExpressionAst`.
    Array(ArrayExpressionAst),
    /// `1, 2, 3`: `ArrayLiteralAst`.
    ArrayLiteral(ArrayLiteralAst),
    /// `@{ … }`: `HashtableAst`.
    Hashtable(HashtableAst),
    /// `{ … }`: `ScriptBlockExpressionAst`.
    ScriptBlock(ScriptBlockExpressionAst),
    /// `( … )`: `ParenExpressionAst`.
    Paren(ParenExpressionAst),
    /// `$( … )`: `SubExpressionAst`.
    SubExpression(SubExpressionAst),
    /// `$using:x`: `UsingExpressionAst`.
    Using(UsingExpressionAst),
    /// An expression that could not be parsed: `ErrorExpressionAst`.
    Error(ErrorExpressionAst),
}

impl ExpressionAst {
    /// Extent of the expression.
    #[must_use]
    pub fn span(&self) -> Span {
        match self {
            ExpressionAst::Constant(node) => node.span,
            ExpressionAst::StringConstant(node) => node.span,
            ExpressionAst::ExpandableString(node) => node.span,
            ExpressionAst::Variable(node) => node.span,
            ExpressionAst::Type(node) => node.span,
            ExpressionAst::Convert(node) => node.span,
            ExpressionAst::Attributed(node) => node.span,
            ExpressionAst::Binary(node) => node.span,
            ExpressionAst::Unary(node) => node.span,
            ExpressionAst::Ternary(node) => node.span,
            ExpressionAst::Member(node) => node.span,
            ExpressionAst::InvokeMember(node) => node.span,
            ExpressionAst::Index(node) => node.span,
            ExpressionAst::Array(node) => node.span,
            ExpressionAst::ArrayLiteral(node) => node.span,
            ExpressionAst::Hashtable(node) => node.span,
            ExpressionAst::ScriptBlock(node) => node.span,
            ExpressionAst::Paren(node) => node.span,
            ExpressionAst::SubExpression(node) => node.span,
            ExpressionAst::Using(node) => node.span,
            ExpressionAst::Error(node) => node.span,
        }
    }
}

/// A number literal: `ConstantExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConstantExpressionAst {
    /// Extent of the literal.
    pub span: Span,
    /// Typed value.
    pub value: Constant,
}

/// Kind of a string constant: `StringConstantType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StringConstantType {
    /// `'text'`.
    SingleQuoted,
    /// `@' … '@`.
    SingleQuotedHereString,
    /// `"text"` without expansion.
    DoubleQuoted,
    /// `@" … "@` without expansion.
    DoubleQuotedHereString,
    /// A bare word in command mode: `Get-Item`, `*.txt`.
    BareWord,
}

/// A string without expansion: `StringConstantExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct StringConstantExpressionAst {
    /// Extent of the string, quotes included.
    pub span: Span,
    /// Value after escapes are resolved.
    pub value: String,
    /// Kind.
    pub string_constant_type: StringConstantType,
}

/// A part of an expandable string.
#[derive(Clone, Debug, PartialEq)]
pub enum ExpandablePart {
    /// Literal text after escapes are resolved.
    Text(String),
    /// An embedded variable (`$x`, `${x}`, `$env:X`) or subexpression
    /// (`$( … )`); member access is not part of a simple variable:
    /// `"$x.Name"` is the variable `$x` followed by the text `.Name`.
    Expression(ExpressionAst),
}

/// A string with expansion: `ExpandableStringExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ExpandableStringExpressionAst {
    /// Extent of the string, quotes included.
    pub span: Span,
    /// The value of PowerShell's `Value` property: the text after escapes
    /// are resolved, with embedded parts in their source form.
    pub value: String,
    /// Kind: [`StringConstantType::DoubleQuoted`],
    /// [`StringConstantType::DoubleQuotedHereString`] or
    /// [`StringConstantType::BareWord`] (a bare word containing `$`).
    pub string_constant_type: StringConstantType,
    /// Literal and embedded parts in order; their concatenation is the
    /// value of the string.
    pub parts: Vec<ExpandablePart>,
}

impl ExpandableStringExpressionAst {
    /// The embedded expressions, as `NestedExpressions` lists them.
    pub fn nested_expressions(&self) -> impl Iterator<Item = &ExpressionAst> {
        self.parts.iter().filter_map(|part| match part {
            ExpandablePart::Expression(expression) => Some(expression),
            ExpandablePart::Text(_) => None,
        })
    }
}

/// A variable: `VariableExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct VariableExpressionAst {
    /// Extent of the variable, `$` or `@` included.
    pub span: Span,
    /// Variable path.
    pub variable_path: VariablePath,
    /// Whether the variable was written `@name` (splatting).
    pub splatted: bool,
}

/// A type literal: `TypeExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeExpressionAst {
    /// Extent of the literal.
    pub span: Span,
    /// Type name.
    pub type_name: TypeName,
}

/// A cast: `ConvertExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConvertExpressionAst {
    /// Extent of the cast.
    pub span: Span,
    /// Target type.
    pub type_constraint: TypeConstraintAst,
    /// Converted expression.
    pub child: Box<ExpressionAst>,
}

/// An attribute applied to an expression: `AttributedExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct AttributedExpressionAst {
    /// Extent of the expression.
    pub span: Span,
    /// Attribute.
    pub attribute: AttributeAst,
    /// Expression the attribute applies to.
    pub child: Box<ExpressionAst>,
}

/// Binary operator; names follow `TokenKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinaryOperator {
    /// `-and`.
    And,
    /// `-or`.
    Or,
    /// `-xor`.
    Xor,
    /// `-band`.
    Band,
    /// `-bor`.
    Bor,
    /// `-bxor`.
    Bxor,
    /// `-shl`.
    Shl,
    /// `-shr`.
    Shr,
    /// `+`.
    Plus,
    /// `-`.
    Minus,
    /// `*`.
    Multiply,
    /// `/`.
    Divide,
    /// `%`.
    Rem,
    /// `-f`.
    Format,
    /// `..`.
    DotDot,
    /// `-join`.
    Join,
    /// `-is`.
    Is,
    /// `-isnot`.
    IsNot,
    /// `-as`.
    As,
    /// `??`.
    QuestionQuestion,
    /// `-eq`, `-ieq`.
    Ieq,
    /// `-ne`, `-ine`.
    Ine,
    /// `-ge`, `-ige`.
    Ige,
    /// `-gt`, `-igt`.
    Igt,
    /// `-lt`, `-ilt`.
    Ilt,
    /// `-le`, `-ile`.
    Ile,
    /// `-like`, `-ilike`.
    Ilike,
    /// `-notlike`, `-inotlike`.
    Inotlike,
    /// `-match`, `-imatch`.
    Imatch,
    /// `-notmatch`, `-inotmatch`.
    Inotmatch,
    /// `-replace`, `-ireplace`.
    Ireplace,
    /// `-contains`, `-icontains`.
    Icontains,
    /// `-notcontains`, `-inotcontains`.
    Inotcontains,
    /// `-in`, `-iin`.
    Iin,
    /// `-notin`, `-inotin`.
    Inotin,
    /// `-split`, `-isplit`.
    Isplit,
    /// `-ceq`.
    Ceq,
    /// `-cne`.
    Cne,
    /// `-cge`.
    Cge,
    /// `-cgt`.
    Cgt,
    /// `-clt`.
    Clt,
    /// `-cle`.
    Cle,
    /// `-clike`.
    Clike,
    /// `-cnotlike`.
    Cnotlike,
    /// `-cmatch`.
    Cmatch,
    /// `-cnotmatch`.
    Cnotmatch,
    /// `-creplace`.
    Creplace,
    /// `-ccontains`.
    Ccontains,
    /// `-cnotcontains`.
    Cnotcontains,
    /// `-cin`.
    Cin,
    /// `-cnotin`.
    Cnotin,
    /// `-csplit`.
    Csplit,
}

/// A binary operation: `BinaryExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct BinaryExpressionAst {
    /// Extent of the operation.
    pub span: Span,
    /// Operator.
    pub operator: BinaryOperator,
    /// Extent of the operator token.
    pub error_position: Span,
    /// Left operand.
    pub left: Box<ExpressionAst>,
    /// Right operand.
    pub right: Box<ExpressionAst>,
}

/// Unary operator; names follow `TokenKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnaryOperator {
    /// `-not`.
    Not,
    /// `!`.
    Exclaim,
    /// `-bnot`.
    Bnot,
    /// `-` (negation).
    Minus,
    /// `+`.
    Plus,
    /// `,` (one-element array).
    Comma,
    /// `-join` (unary).
    Join,
    /// `-split`, `-isplit` (unary).
    Isplit,
    /// `-csplit` (unary).
    Csplit,
    /// `++` before the operand.
    PlusPlus,
    /// `--` before the operand.
    MinusMinus,
    /// `++` after the operand.
    PostfixPlusPlus,
    /// `--` after the operand.
    PostfixMinusMinus,
}

/// A unary operation: `UnaryExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct UnaryExpressionAst {
    /// Extent of the operation.
    pub span: Span,
    /// Operator.
    pub operator: UnaryOperator,
    /// Operand.
    pub child: Box<ExpressionAst>,
}

/// `a ? b : c`: `TernaryExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct TernaryExpressionAst {
    /// Extent of the expression.
    pub span: Span,
    /// Condition.
    pub condition: Box<ExpressionAst>,
    /// Value when the condition is true.
    pub if_true: Box<ExpressionAst>,
    /// Value when the condition is false.
    pub if_false: Box<ExpressionAst>,
}

/// Member access: `MemberExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct MemberExpressionAst {
    /// Extent of the expression.
    pub span: Span,
    /// Object or type whose member is read.
    pub expression: Box<ExpressionAst>,
    /// Member name: a [`StringConstantExpressionAst`] for a written name, or
    /// an expression (`$x.$name`, `$x.($expr)`).
    pub member: Box<ExpressionAst>,
    /// `::` access.
    pub is_static: bool,
    /// `?.` access.
    pub null_conditional: bool,
}

/// Method call: `InvokeMemberExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct InvokeMemberExpressionAst {
    /// Extent of the expression.
    pub span: Span,
    /// Object or type whose method is called.
    pub expression: Box<ExpressionAst>,
    /// Method name, as in [`MemberExpressionAst::member`].
    pub member: Box<ExpressionAst>,
    /// Arguments.
    pub arguments: Vec<ExpressionAst>,
    /// Generic method type arguments: `$x.Method[string]()`.
    pub generic_type_arguments: Vec<TypeName>,
    /// `::` call.
    pub is_static: bool,
    /// `?.` call.
    pub null_conditional: bool,
}

/// Indexing: `IndexExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexExpressionAst {
    /// Extent of the expression.
    pub span: Span,
    /// Indexed object.
    pub target: Box<ExpressionAst>,
    /// Index; an array literal for multiple indexes (`$a[0,2]`).
    pub index: Box<ExpressionAst>,
    /// `?[` indexing.
    pub null_conditional: bool,
}

/// `@( … )`: `ArrayExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ArrayExpressionAst {
    /// Extent of the expression.
    pub span: Span,
    /// Statements whose output forms the array.
    pub sub_expression: StatementBlockAst,
}

/// `1, 2, 3`: `ArrayLiteralAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ArrayLiteralAst {
    /// Extent of the literal.
    pub span: Span,
    /// Elements.
    pub elements: Vec<ExpressionAst>,
}

/// `@{ … }`: `HashtableAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct HashtableAst {
    /// Extent of the literal.
    pub span: Span,
    /// Key and value pairs in source order; a value is a statement
    /// (`@{ a = if ($c) { 1 } }`).
    pub key_value_pairs: Vec<(ExpressionAst, StatementAst)>,
}

/// `{ … }`: `ScriptBlockExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptBlockExpressionAst {
    /// Extent of the literal, braces included.
    pub span: Span,
    /// Script block.
    pub script_block: Arc<ScriptBlockAst>,
}

/// `( … )`: `ParenExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParenExpressionAst {
    /// Extent of the expression, parentheses included.
    pub span: Span,
    /// Enclosed pipeline.
    pub pipeline: Box<PipelineBaseAst>,
}

/// `$( … )`: `SubExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct SubExpressionAst {
    /// Extent of the expression.
    pub span: Span,
    /// Enclosed statements.
    pub sub_expression: StatementBlockAst,
}

/// `$using:x`: `UsingExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct UsingExpressionAst {
    /// Extent of the expression.
    pub span: Span,
    /// The variable, possibly with member access or indexing.
    pub sub_expression: Box<ExpressionAst>,
}

/// An expression that could not be parsed: `ErrorExpressionAst`.
#[derive(Clone, Debug, PartialEq)]
pub struct ErrorExpressionAst {
    /// Extent of the expression.
    pub span: Span,
    /// Parts that were parsed.
    pub nested: Vec<ExpressionAst>,
}

#[cfg(test)]
mod tests {
    use super::{Span, TypeName};

    /// Creates a simple type name for the tests.
    fn simple(name: &str) -> TypeName {
        TypeName::Simple {
            span: Span::default(),
            name: name.to_owned(),
            assembly: None,
        }
    }

    /// Covers the case: full name of generic and array types.
    #[test]
    fn full_name_of_generic_and_array_types() {
        let list = TypeName::Generic {
            span: Span::default(),
            base: Box::new(simple("System.Collections.Generic.Dictionary")),
            arguments: vec![simple("string"), simple("int")],
        };
        assert_eq!(
            list.full_name(),
            "System.Collections.Generic.Dictionary[string,int]"
        );
        let matrix = TypeName::Array {
            span: Span::default(),
            element: Box::new(simple("string")),
            rank: 2,
        };
        assert_eq!(matrix.full_name(), "string[,]");
        let vector = TypeName::Array {
            span: Span::default(),
            element: Box::new(simple("int")),
            rank: 1,
        };
        assert_eq!(vector.full_name(), "int[]");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
