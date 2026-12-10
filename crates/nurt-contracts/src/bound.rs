// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::bound
// Responsibility:   Bound syntax tree `nurt-bound/1`.
// Dependencies:     flow, schemars, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Bound syntax tree `nurt-bound/1`.
//!
//! Binding a surface tree ([`crate::ast::AstDocument`]) with the command
//! catalog produces a bound tree. The bound tree is a separate document with
//! its own schema, `nurt-bound-1.schema.json`. Compared with the surface tree
//! it records:
//!
//! * the catalog revision (`catalog_rev`) and the correction tables revision
//!   (`corr_rev`) used to produce it;
//! * the canonical command name of every stage, its effect kind (`effect`),
//!   its execution phase (`phase`) and whether it blocks the call by waiting
//!   (`waits`);
//! * every parameter of the command signature by name, in signature order,
//!   with every default value written explicitly and marked `default: true`;
//! * literals cast to the type of their place (`path`, `glob`, `instant`,
//!   `key`, `enum`, `range`) and bare identifiers resolved to enumeration
//!   values or record fields;
//! * short source forms expanded to their single canonical pipeline.
//!
//! The log and the report store the bound tree, so a later change of a
//! default value never changes the meaning of a recorded program. Value nodes
//! of the bound tree carry no source range.
//!
//! # Examples
//!
//! ```
//! use nurt_contracts::bound::{
//!     BOUND_VERSION, BoundArg, BoundDocument, BoundExpr, BoundHead, BoundPipeline,
//!     BoundProgram, BoundStage, BoundStatement, Phase,
//! };
//! use nurt_contracts::kinds::EffectKind;
//!
//! let stage = BoundStage {
//!     name: "ports".to_owned(),
//!     effect: EffectKind::Read,
//!     phase: Phase::Source,
//!     waits: false,
//!     args: vec![
//!         BoundArg::given("state", BoundExpr::Enum { v: "listen".to_owned() }),
//!         BoundArg::from_default("protocol", BoundExpr::Enum { v: "any".to_owned() }),
//!     ],
//!     span: None,
//! };
//! let document = BoundDocument::new(
//!     "cat-1",
//!     "corr-1",
//!     BoundProgram {
//!         statements: vec![BoundStatement::Pipeline(BoundPipeline {
//!             head: BoundHead::Stage(stage),
//!             stages: Vec::new(),
//!             span: None,
//!         })],
//!     },
//! );
//! let json = serde_json::to_value(&document)?;
//! assert_eq!(json["bound"], BOUND_VERSION);
//! assert_eq!(json["program"]["statements"][0]["head"]["effect"], "read");
//! assert_eq!(json["program"]["statements"][0]["head"]["args"][1]["default"], true);
//! # Ok::<(), serde_json::Error>(())
//! ```

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ast::{AST_VERSION, BinOp, ChainOp, Meta, Span, UnOp};
use crate::kinds::EffectKind;

mod flow;

pub use flow::{
    BoundBranch, BoundCall, BoundChain, BoundDefine, BoundEach, BoundExit, BoundHandler, BoundJump,
    BoundLimit, BoundOnExit, BoundOnSignal, BoundParam, BoundParams, BoundRepeat, BoundReturn,
    BoundSteps, BoundTry, BoundWhen, BoundWhile, BoundWith, DEFAULT_MAX_DEPTH,
    DEFAULT_MAX_ITERATIONS, DEFAULT_MAX_TIME_MS, FLOW_BOUND_KINDS,
};

/// Name of the bound tree format.
pub const BOUND_FORMAT: &str = "nurt-bound/1";

/// Bound tree version written into the member `"bound"` by this version of
/// the contract.
pub const BOUND_VERSION: &str = "1.2";

/// Media type of a bound tree encoded as JSON.
pub const BOUND_MEDIA_TYPE_JSON: &str = "application/vnd.nurt.bound+json; v=1";

/// Media type of a bound tree encoded as deterministic CBOR.
pub const BOUND_MEDIA_TYPE_CBOR: &str = "application/vnd.nurt.bound+cbor; v=1";

/// Node kinds of the bound tree: the admissible values of the member `"t"`.
///
/// A reader reports node kinds outside this list with `E_AST_VERSION`.
pub const BOUND_KINDS: [&str; 42] = [
    "let",
    "pipeline",
    "stage",
    "ref",
    "null",
    "bool",
    "int",
    "num",
    "text",
    "path",
    "glob",
    "key",
    "enum",
    "instant",
    "size",
    "dur",
    "regex",
    "list",
    "map",
    "range",
    "sub",
    "field",
    "call",
    "un",
    "bin",
    "spread",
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
    "with",
];

/// Root of a bound tree document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoundDocument {
    /// Version of the surface tree format the program was bound from,
    /// `MAJOR.MINOR`; see [`AST_VERSION`].
    pub nurt: String,
    /// Bound tree version, `MAJOR.MINOR`; see [`BOUND_VERSION`].
    pub bound: String,
    /// Revision of the command catalog used for binding.
    pub catalog_rev: String,
    /// Revision of the correction tables applied before binding.
    pub corr_rev: String,
    /// The bound program.
    pub program: BoundProgram,
    /// Free-form metadata; excluded from `ast_hash`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<Meta>,
}

impl BoundDocument {
    /// Creates a document of the current format versions without metadata.
    #[must_use]
    pub fn new(
        catalog_rev: impl Into<String>,
        corr_rev: impl Into<String>,
        program: BoundProgram,
    ) -> Self {
        Self {
            nurt: AST_VERSION.to_owned(),
            bound: BOUND_VERSION.to_owned(),
            catalog_rev: catalog_rev.into(),
            corr_rev: corr_rev.into(),
            program,
            meta: None,
        }
    }
}

/// A bound program: statements executed in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoundProgram {
    /// Statements in source order; at least one.
    pub statements: Vec<BoundStatement>,
}

/// A statement of a bound program.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "t", rename_all = "snake_case")]
#[non_exhaustive]
pub enum BoundStatement {
    /// `let name = pipeline`.
    Let(BoundLet),
    /// A pipeline.
    Pipeline(BoundPipeline),
    /// Conditional.
    When(BoundWhen),
    /// Loop over records.
    Each(BoundEach),
    /// Loop that tests its condition after the body.
    Repeat(BoundRepeat),
    /// Loop that tests its condition before the body.
    While(BoundWhile),
    /// Ends the innermost loop.
    Break(BoundJump),
    /// Starts the next iteration of the innermost loop.
    Continue(BoundJump),
    /// Several changes in one call.
    Steps(BoundSteps),
    /// Definition of a function.
    Define(BoundDefine),
    /// Parameters of a script.
    Params(BoundParams),
    /// Statements joined with `&&` and `||`.
    Chain(BoundChain),
    /// Error handling.
    Try(BoundTry),
    /// Cleanup at the end of the program.
    OnExit(BoundOnExit),
    /// Cleanup on a signal.
    OnSignal(BoundOnSignal),
    /// Ends a function with a value.
    Return(BoundReturn),
    /// Ends the program with an exit code.
    Exit(BoundExit),
    /// Block with a directory and an environment.
    With(BoundWith),
}

/// Bound named result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct BoundLet {
    /// Name of the result, `[a-z][a-z0-9_]*`.
    pub name: String,
    /// Pipeline whose result is bound to the name.
    #[serde(
        serialize_with = "tagged::serialize_pipeline",
        deserialize_with = "tagged::deserialize_pipeline"
    )]
    #[schemars(with = "tagged::PipelineNode")]
    pub value: BoundPipeline,
    /// Source range of the surface statement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Bound pipeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct BoundPipeline {
    /// First element: a stage or a reference to a named result.
    pub head: BoundHead,
    /// Stages after the head, in order; possibly empty.
    #[serde(
        serialize_with = "tagged::serialize_stages",
        deserialize_with = "tagged::deserialize_stages"
    )]
    #[schemars(with = "Vec<tagged::StageNode>")]
    pub stages: Vec<BoundStage>,
    /// Source range of the surface pipeline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Head of a bound pipeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "t", rename_all = "snake_case")]
#[non_exhaustive]
pub enum BoundHead {
    /// A command.
    Stage(BoundStage),
    /// A named result.
    Ref(BoundRef),
    /// A call of a defined function.
    Call(BoundCall),
}

/// Name of the function that marks the value of a pipeline written in
/// parentheses where an argument of a stage takes a text or a path
/// (`run ["git", "checkout", (run ["git", "rev-parse", "HEAD"])]`).
///
/// The binder writes the call `output_of(<pipeline>)`; the executor runs the
/// pipeline before the stage that holds the argument and replaces the call by
/// its value: the standard output of a `run` without the trailing line
/// breaks, or the only field of the only record of a reading pipeline. The
/// name cannot be written in a program, because it is not a function of the
/// language.
pub const OUTPUT_OF: &str = "output_of";

/// Name of the expression function that calls a function of the program
/// through a text that holds its name: `call("name", argument, …)`.
pub const CALL_BY_NAME: &str = "call";

/// Names of the call parameters that can be written on a stage; they follow
/// the parameters of the signature in [`BoundStage::args`].
pub const STAGE_CALL_PARAMETERS: [&str; 2] = ["privilege", "as_user"];

/// Bound command invocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct BoundStage {
    /// Canonical command name from the catalog, after correction: one
    /// identifier or a group and an identifier joined by `.`.
    pub name: String,
    /// Effect kind of the stage, taken from the catalog.
    pub effect: EffectKind,
    /// Execution phase of the stage.
    pub phase: Phase,
    /// `true` when the stage blocks the call by waiting (for example `sleep`
    /// or `run` with a long `wait`); omitted when `false`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub waits: bool,
    /// Every parameter of the command signature, in signature order. The
    /// pipeline checked by `verify` is the value of its parameter `check`.
    pub args: Vec<BoundArg>,
    /// Source range of the surface stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

impl BoundStage {
    /// Text of the call parameter `name` (`privilege` or `as_user`) written on
    /// the stage, when it was written.
    #[must_use]
    pub fn call_parameter(&self, name: &str) -> Option<&str> {
        self.args
            .iter()
            .find(|arg| arg.name == name && !arg.default)
            .and_then(|arg| match &arg.value {
                BoundExpr::Text { v } | BoundExpr::Enum { v } => Some(v.as_str()),
                _ => None,
            })
    }
}

/// Execution phase of a bound stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Phase {
    /// The head stage that produces records.
    Source,
    /// A transformation of records before the effect.
    Transform,
    /// A check before the effect; failure changes nothing.
    Check,
    /// The single change stage of the pipeline.
    Mutate,
    /// The single program-running stage of the pipeline.
    Run,
    /// A check or transformation of the records produced by the effect; a
    /// failed check is reported without rolling the effect back.
    After,
    /// The `verify` stage; failure rolls the effect back.
    Verify,
}

impl Phase {
    /// Returns `true` for the phases of the effect stage.
    #[must_use]
    pub fn is_effect(self) -> bool {
        matches!(self, Self::Mutate | Self::Run)
    }
}

/// A bound argument: one parameter of the signature with its value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoundArg {
    /// Parameter name.
    pub name: String,
    /// Value cast to the parameter type; `null` when the parameter has no
    /// value.
    pub value: BoundExpr,
    /// `true` when the binder inserted the value from the catalog default;
    /// omitted when `false`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub default: bool,
    /// Source range of the surface argument; absent for defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

impl BoundArg {
    /// Creates an argument whose value was written in the program.
    #[must_use]
    pub fn given(name: impl Into<String>, value: BoundExpr) -> Self {
        Self {
            name: name.into(),
            value,
            default: false,
            span: None,
        }
    }

    /// Creates an argument whose value the binder took from the catalog
    /// default.
    #[must_use]
    pub fn from_default(name: impl Into<String>, value: BoundExpr) -> Self {
        Self {
            name: name.into(),
            value,
            default: true,
            span: None,
        }
    }
}

/// Reference to a named result in a bound tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct BoundRef {
    /// Name of the result, without `@`.
    pub name: String,
    /// Field path after the name; omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<String>,
}

/// Name of the reference to the records of the last result of the session.
pub const SESSION_LAST: &str = "last";

/// Name of the reference to the files changed in the session.
pub const SESSION_CHANGED: &str = "changed";

/// Name of the reference to the calls of the session that failed.
pub const SESSION_FAILED: &str = "failed";

/// Names that a program reads as `@name` without defining them: the facts of
/// the session, which the engine gives to the program as lists of records.
pub const SESSION_REFS: [&str; 3] = [SESSION_LAST, SESSION_CHANGED, SESSION_FAILED];

/// A typed value or expression of a bound tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "t", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum BoundExpr {
    /// No value.
    Null,
    /// Boolean.
    Bool {
        /// Value.
        v: bool,
    },
    /// Integer.
    Int {
        /// Value.
        v: i64,
    },
    /// Number with a fraction.
    Num {
        /// Value.
        v: f64,
    },
    /// Text.
    Text {
        /// Value.
        v: String,
    },
    /// Bytes. The JSON form is standard base64.
    Bytes {
        /// Byte value.
        v: crate::value::Bytes,
    },
    /// Absolute path in canonical form.
    Path {
        /// Path.
        v: String,
    },
    /// Glob pattern.
    Glob {
        /// Pattern.
        v: String,
    },
    /// Key in a structured document.
    Key {
        /// Key in canonical text form.
        v: String,
    },
    /// Enumeration value.
    Enum {
        /// Value.
        v: String,
    },
    /// Point in time, RFC 3339.
    Instant {
        /// Instant text.
        v: String,
    },
    /// Size in bytes.
    Size {
        /// Bytes.
        v: u64,
    },
    /// Duration in milliseconds.
    Dur {
        /// Milliseconds.
        v: u64,
    },
    /// Regular expression.
    Regex {
        /// Pattern.
        v: String,
        /// Flags from `imsx` in this order, possibly empty.
        flags: String,
    },
    /// List.
    List {
        /// Elements in order.
        items: Vec<BoundExpr>,
    },
    /// Map.
    Map {
        /// Entries in source order.
        entries: Vec<BoundMapEntry>,
    },
    /// Inclusive integer range; a single integer `n` binds to `n..n`.
    Range {
        /// Lower bound; absent when open.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lo: Option<i64>,
        /// Upper bound; absent when open.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hi: Option<i64>,
    },
    /// Reference to a named result.
    Ref(BoundRef),
    /// Sub-pipeline value: the `check` of `verify`, `schedule.create action:`.
    Sub {
        /// The pipeline.
        #[serde(
            serialize_with = "tagged::serialize_pipeline",
            deserialize_with = "tagged::deserialize_pipeline"
        )]
        #[schemars(with = "tagged::PipelineNode")]
        p: BoundPipeline,
    },
    /// Field of the current record, or of another expression when `of` is
    /// present.
    Field {
        /// Field name.
        name: String,
        /// Expression whose field is read.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        of: Option<Box<BoundExpr>>,
    },
    /// Function call.
    Call {
        /// Function name.
        #[serde(rename = "fn")]
        function: String,
        /// Arguments in order.
        args: Vec<BoundExpr>,
    },
    /// Unary operation.
    Un {
        /// Operator.
        op: UnOp,
        /// Operand.
        x: Box<BoundExpr>,
    },
    /// Binary operation.
    Bin {
        /// Operator.
        op: BinOp,
        /// Left operand.
        l: Box<BoundExpr>,
        /// Right operand.
        r: Box<BoundExpr>,
    },
    /// Spread of a list into the enclosing list.
    Spread {
        /// Spread expression.
        x: Box<BoundExpr>,
    },
}

/// Entry of a bound map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoundMapEntry {
    /// Key.
    pub k: String,
    /// Value.
    pub v: BoundExpr,
}

/// Reports whether the value is false.
fn is_false(value: &bool) -> bool {
    !*value
}

/// Serialization of bound pipelines and stages that appear outside a tagged
/// union but still carry their member `"t"`.
mod tagged {
    use schemars::JsonSchema;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{BoundPipeline, BoundStage};

    #[derive(Serialize)]
    #[serde(tag = "t", rename_all = "snake_case")]
    enum PipelineRef<'a> {
        Pipeline(&'a BoundPipeline),
    }

    #[derive(Deserialize, JsonSchema)]
    #[serde(tag = "t", rename_all = "snake_case")]
    pub(super) enum PipelineNode {
        Pipeline(BoundPipeline),
    }

    #[derive(Serialize)]
    #[serde(tag = "t", rename_all = "snake_case")]
    enum StageRef<'a> {
        Stage(&'a BoundStage),
    }

    #[derive(Deserialize, JsonSchema)]
    #[serde(tag = "t", rename_all = "snake_case")]
    pub(super) enum StageNode {
        Stage(BoundStage),
    }

    /// Serializes the bound pipeline.
    pub(super) fn serialize_pipeline<S: Serializer>(
        pipeline: &BoundPipeline,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        PipelineRef::Pipeline(pipeline).serialize(serializer)
    }

    pub(super) fn deserialize_pipeline<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BoundPipeline, D::Error> {
        let PipelineNode::Pipeline(pipeline) = PipelineNode::deserialize(deserializer)?;
        Ok(pipeline)
    }

    /// Serializes the bound stages.
    pub(super) fn serialize_stages<S: Serializer>(
        stages: &[BoundStage],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(stages.iter().map(StageRef::Stage))
    }

    pub(super) fn deserialize_stages<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<BoundStage>, D::Error> {
        let nodes = Vec::<StageNode>::deserialize(deserializer)?;
        Ok(nodes
            .into_iter()
            .map(|StageNode::Stage(stage)| stage)
            .collect())
    }

    /// Serializes the optional bound stage.
    pub(super) fn serialize_optional_stage<S: Serializer>(
        stage: &Option<BoundStage>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match stage {
            Some(stage) => StageRef::Stage(stage).serialize(serializer),
            None => serializer.serialize_none(),
        }
    }

    pub(super) fn deserialize_optional_stage<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<BoundStage>, D::Error> {
        let node = Option::<StageNode>::deserialize(deserializer)?;
        Ok(node.map(|StageNode::Stage(stage)| stage))
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
