// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::ast::flow
// Responsibility:   Control constructs of the surface tree: conditions, loops, `steps`, functions and script parameters.
// Dependencies:     schemars, serde
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Control constructs of the surface tree: conditions, loops, `steps`,
//! functions and script parameters.
//!
//! Every construct is a statement node; a block is a list of statements.
//! No construct holds program text: conditions and values are expressions of
//! the tree, so a construct is checked before any effect and executed as one
//! journal entry.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Arg, Expr, Head, Span, Statement};

/// Names of the node kinds this module adds to the surface tree.
pub const FLOW_KINDS: [&str; 17] = [
    "when",
    "each",
    "repeat",
    "while",
    "break",
    "continue",
    "steps",
    "define",
    "params",
    "chain",
    "try",
    "on_exit",
    "on_signal",
    "return",
    "exit",
    "import",
    "with",
];

/// A branch of a `when`: a condition and the block that runs when it is the
/// first condition that holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Branch {
    /// Condition of the branch; a `bool` expression.
    pub cond: Expr,
    /// Statements of the branch, at least one.
    pub body: Vec<Statement>,
    /// Source range, from the keyword to the closing brace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Conditional: `when c { … } otherwise when d { … } otherwise { … }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct When {
    /// The `when` branch followed by every `otherwise when` branch.
    pub branches: Vec<Branch>,
    /// The `otherwise` block; absent when the construct has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub otherwise: Option<Vec<Statement>>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Loop over the records of an expression: `each (find …) as f { … }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Each {
    /// Expression whose records the loop visits, in input order.
    pub source: Expr,
    /// Name bound to the record of the iteration; referenced as `@name`.
    pub name: String,
    /// Named options: `parallel`, `atomic`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Arg>,
    /// Statements of the body.
    pub body: Vec<Statement>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Loop that tests its condition after each run of the body:
/// `repeat until: c every: 5s limit: 2m { … }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Repeat {
    /// Named options: `until` (required), `every`, `limit`, `atomic`.
    pub options: Vec<Arg>,
    /// Statements of the body.
    pub body: Vec<Statement>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Loop that tests its condition before each run of the body:
/// `while c limit: 20 { … }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct While {
    /// Condition; a `bool` expression.
    pub cond: Expr,
    /// Named options: `limit`, `atomic`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Arg>,
    /// Statements of the body.
    pub body: Vec<Statement>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// `break` or `continue`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Jump {
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Connector between two statements of a chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChainOp {
    /// `&&`: the next statement runs when the previous one succeeded.
    And,
    /// `||`: the next statement runs when the previous one failed.
    Or,
}

/// Statements joined with `&&` and `||`: `a && b || c`.
///
/// A statement succeeds when it ends without an error and, for a program run,
/// with the exit code 0. The connectors are evaluated from left to right with
/// equal precedence. A statement that fails with an error is rolled back
/// before the next statement runs; a chain that ends with an error rolls
/// back the whole construct, as every construct does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Chain {
    /// The joined statements, at least two: pipelines, `break`, `continue`,
    /// `return` and `exit`.
    pub items: Vec<Statement>,
    /// The connectors between the statements; one fewer than `items`.
    pub ops: Vec<ChainOp>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// The handler of a `try`: `on_error as e { … }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Handler {
    /// Name bound to the error record inside the handler; the record has the
    /// fields `code`, `message` and `step`, all of type `text`. Absent when
    /// the handler does not read the error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Statements of the handler, at least one.
    pub body: Vec<Statement>,
    /// Source range, from the keyword to the closing brace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Error handling: `try { … } on_error as e { … } finally { … }`.
///
/// The `try` block is all or nothing: a failure rolls back the reversible
/// changes of the block before the handler runs. The `finally` block runs
/// after the block and the handler, whether they succeeded or not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Try {
    /// Statements of the guarded block, at least one.
    pub body: Vec<Statement>,
    /// The handler; absent when the construct has only a `finally` block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_error: Option<Handler>,
    /// The block that always runs last; absent when the construct has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finally: Option<Vec<Statement>>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Cleanup that runs when the program ends: `on_exit { … }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct OnExit {
    /// Statements of the cleanup, at least one.
    pub body: Vec<Statement>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Cleanup that runs when the program receives a signal:
/// `on_signal interrupt { … }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct OnSignal {
    /// Name of the signal: `interrupt`, `terminate` or `hangup`.
    pub signal: String,
    /// Statements of the cleanup, at least one.
    pub body: Vec<Statement>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Ends a function and gives its value: `return @n * 2`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Return {
    /// The value; absent for a function that gives no value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Expr>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Ends the program with an exit code: `exit 3`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Exit {
    /// The exit code, an integer from 0 to 255; absent means 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<Expr>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Loads the functions of a script file: `import "/srv/lib/deploy.nurt"`.
///
/// The engine replaces the statement with the `define` statements of the
/// file before the program is bound; the file runs no effect. A file that
/// holds anything but `define` and `import` statements is refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Import {
    /// Path of the file, absolute or relative to the importing file.
    pub path: String,
    /// Names of the functions to load; empty loads every function of the
    /// file. The functions keep their own names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Block with a directory and an environment: `with cwd: "/srv/app" { … }`.
///
/// Options: `cwd`, the directory of relative paths and of programs, and
/// `env`, variables added to every program run in the block. The block is a
/// scope: nothing it sets is visible after it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct With {
    /// Named options: `cwd`, `env`.
    pub options: Vec<Arg>,
    /// Statements of the block, at least one.
    pub body: Vec<Statement>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Several changes in one call: `steps { … }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Steps {
    /// Steps in order, at least one.
    pub body: Vec<Statement>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Name of the command that, standing last in a `steps` block or in a script,
/// checks all the steps before it.
const VERIFY_COMMAND: &str = "verify";

/// Whether the statement is a `verify` that stands alone: a pipeline of the
/// one stage `verify`. At the end of a `steps` block or of a script it is not
/// a step but the check of all the steps before it.
#[must_use]
pub fn is_block_verify(statement: &Statement) -> bool {
    match statement {
        Statement::Pipeline(pipeline) => {
            pipeline.stages.is_empty()
                && matches!(&pipeline.head, Head::Stage(stage) if stage.name == VERIFY_COMMAND)
        }
        _ => false,
    }
}

/// Number of the leading `params` and `define` statements of a script that
/// ends with a stand-alone `verify` and has at least one step before it; the
/// statements from that position up to the `verify` are the steps of one
/// block. `None` for any other program.
#[must_use]
pub fn verified_script_head(statements: &[Statement]) -> Option<usize> {
    if !statements.last().is_some_and(is_block_verify) {
        return None;
    }
    let head = statements
        .iter()
        .take_while(|statement| matches!(statement, Statement::Params(_) | Statement::Define(_)))
        .count();
    (statements.len() - head >= 2).then_some(head)
}

/// Declaration of a typed parameter of a function or of a script.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Param {
    /// Parameter name, `[a-z][a-z0-9_]*`.
    pub name: String,
    /// Type name, for example `path`, `int`, `bool`, `text`.
    #[serde(rename = "type")]
    pub ty: String,
    /// Default value; absent for a required parameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Expr>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Definition of a function: `define name(a: path, b: int = 7) { … }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Define {
    /// Function name, `[a-z][a-z0-9_]*`.
    pub name: String,
    /// Declared parameters in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    /// Type of the value the function gives, `-> int`; absent for a function
    /// whose value is the list of records of its last statement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<String>,
    /// Statements of the body, at least one.
    pub body: Vec<Statement>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Parameters of a `.nurt` file: `params { dir: path  days: int = 30 }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Params {
    /// Declared parameters in order.
    pub params: Vec<Param>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
