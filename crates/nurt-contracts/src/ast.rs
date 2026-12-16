// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::ast
// Responsibility:   Surface syntax tree `nurt-ast/1`.
// Dependencies:     flow, schemars, serde
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Surface syntax tree `nurt-ast/1`.
//!
//! The parser turns program text of any syntax variant into a surface tree.
//! The surface tree does not depend on the command catalog: positional
//! arguments keep their order, literals keep their written kind (a path, a
//! glob, an instant and a key are `text` nodes) and no default value is added.
//! Binding a surface tree with a catalog produces the bound tree
//! [`crate::bound::BoundDocument`].
//!
//! Every node object carries its kind in the member `"t"`. Optional members
//! are omitted when absent. The normative definition of the JSON form is the
//! published schema `nurt-ast-1.schema.json`.
//!
//! # Examples
//!
//! ```
//! use nurt_contracts::ast::{
//!     AST_VERSION, Arg, AstDocument, Expr, Head, Pipeline, Program, Stage, Statement,
//! };
//!
//! let stage = Stage {
//!     name: "find".to_owned(),
//!     args: vec![Arg {
//!         name: None,
//!         value: Expr::Text { v: "/srv/app".to_owned(), span: None },
//!         span: None,
//!     }],
//!     span: None,
//! };
//! let document = AstDocument::new(Program {
//!     statements: vec![Statement::Pipeline(Pipeline {
//!         head: Head::Stage(stage),
//!         stages: Vec::new(),
//!         span: None,
//!     })],
//! });
//! let json = serde_json::to_value(&document)?;
//! assert_eq!(json["nurt"], AST_VERSION);
//! assert_eq!(json["program"]["statements"][0]["head"]["t"], "stage");
//! # Ok::<(), serde_json::Error>(())
//! ```

use std::borrow::Cow;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

mod flow;

pub use flow::{
    Branch, Chain, ChainOp, Define, Each, Exit, FLOW_KINDS, Handler, Import, Jump, OnExit,
    OnSignal, Param, Params, Repeat, Return, Steps, Try, When, While, With, is_block_verify,
    verified_script_head,
};

/// Name of the surface tree format.
pub const AST_FORMAT: &str = "nurt-ast/1";

/// Format version written into the member `"nurt"` of a surface tree by this
/// version of the contract.
pub const AST_VERSION: &str = "1.2";

/// Media type of a surface tree encoded as JSON.
pub const AST_MEDIA_TYPE_JSON: &str = "application/vnd.nurt.ast+json; v=1";

/// Media type of a surface tree encoded as deterministic CBOR.
pub const AST_MEDIA_TYPE_CBOR: &str = "application/vnd.nurt.ast+cbor; v=1";

/// Prefix of an `ast_hash` value.
pub const AST_HASH_PREFIX: &str = "sha256:";

/// Largest magnitude of an integer in a tree, 2^53 - 1.
///
/// Larger integers are not represented exactly by canonical JSON (RFC 8785);
/// a larger literal in program text is a lexical error.
pub const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;

/// Largest length of an identifier in bytes.
pub const MAX_IDENTIFIER_LENGTH: usize = 64;

/// Reserved words of the language.
///
/// A reserved word is not admissible as the name of a `let` result, as the
/// name of a reference or as an `ident` node; it remains admissible as a
/// parameter name and as a map key.
pub const KEYWORDS: [&str; 8] = ["let", "true", "false", "null", "and", "or", "not", "in"];

/// Node kinds of the surface tree: the admissible values of the member `"t"`.
///
/// A reader reports node kinds outside this list with `E_AST_VERSION`.
pub const SURFACE_KINDS: [&str; 40] = [
    "let",
    "pipeline",
    "stage",
    "ref",
    "text",
    "ident",
    "regex",
    "int",
    "num",
    "size",
    "dur",
    "bool",
    "null",
    "key",
    "list",
    "map",
    "spread",
    "field",
    "call",
    "un",
    "bin",
    "range",
    "sub",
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

/// Free-form metadata of a tree document.
///
/// The members `source` (program text), `variant` (`a`, `b` or `c`) and
/// `comments` (objects with `span` and `text`, the text without the leading
/// `#`) have the meaning given in the schema; other members are preserved.
/// Metadata is informative only and is excluded from `ast_hash`.
pub type Meta = serde_json::Map<String, serde_json::Value>;

/// Root of a surface tree document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AstDocument {
    /// Format version, `MAJOR.MINOR`; see [`AST_VERSION`].
    pub nurt: String,
    /// The program.
    pub program: Program,
    /// Free-form metadata; excluded from `ast_hash`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<Meta>,
}

impl AstDocument {
    /// Creates a document of the current format version without metadata.
    #[must_use]
    pub fn new(program: Program) -> Self {
        Self {
            nurt: AST_VERSION.to_owned(),
            program,
            meta: None,
        }
    }
}

/// A program: statements executed in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Program {
    /// Statements in source order; at least one.
    pub statements: Vec<Statement>,
}

/// A statement of a program.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "t", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Statement {
    /// `let name = pipeline`.
    Let(Let),
    /// A pipeline.
    Pipeline(Pipeline),
    /// Conditional, `when … { … } otherwise { … }`.
    When(When),
    /// Loop over records, `each … as name { … }`.
    Each(Each),
    /// Loop with a condition after the body, `repeat until: … { … }`.
    Repeat(Repeat),
    /// Loop with a condition before the body, `while … { … }`.
    While(While),
    /// Ends the innermost loop.
    Break(Jump),
    /// Starts the next iteration of the innermost loop.
    Continue(Jump),
    /// Several changes in one call, `steps { … }`.
    Steps(Steps),
    /// Definition of a function, `define name(…) { … }`.
    Define(Define),
    /// Parameters of a script, `params { … }`.
    Params(Params),
    /// Statements joined with `&&` and `||`.
    Chain(Chain),
    /// Error handling, `try { … } on_error as e { … } finally { … }`.
    Try(Try),
    /// Cleanup at the end of the program, `on_exit { … }`.
    OnExit(OnExit),
    /// Cleanup on a signal, `on_signal interrupt { … }`.
    OnSignal(OnSignal),
    /// Ends a function with a value, `return @n`.
    Return(Return),
    /// Ends the program with an exit code, `exit 3`.
    Exit(Exit),
    /// Loads the functions of a script file, `import "/srv/lib/deploy.nurt"`.
    Import(Import),
    /// Block with a directory and an environment, `with cwd: "/srv/app" { … }`.
    With(With),
}

impl Statement {
    /// Source range of the statement, when the tree carries one.
    #[must_use]
    pub fn span(&self) -> Option<Span> {
        match self {
            Self::Let(node) => node.span,
            Self::Pipeline(node) => node.span,
            Self::When(node) => node.span,
            Self::Each(node) => node.span,
            Self::Repeat(node) => node.span,
            Self::While(node) => node.span,
            Self::Break(node) | Self::Continue(node) => node.span,
            Self::Steps(node) => node.span,
            Self::Define(node) => node.span,
            Self::Params(node) => node.span,
            Self::Chain(node) => node.span,
            Self::Try(node) => node.span,
            Self::OnExit(node) => node.span,
            Self::OnSignal(node) => node.span,
            Self::Return(node) => node.span,
            Self::Exit(node) => node.span,
            Self::Import(node) => node.span,
            Self::With(node) => node.span,
        }
    }
}

/// Named result: `let recent = find … |> filter …`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Let {
    /// Name of the result, `[a-z][a-z0-9_]*`; referenced as `@name`.
    pub name: String,
    /// Pipeline whose result is bound to the name.
    #[serde(
        serialize_with = "tagged::serialize_pipeline",
        deserialize_with = "tagged::deserialize_pipeline"
    )]
    #[schemars(with = "tagged::PipelineNode")]
    pub value: Pipeline,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// A pipeline: a head followed by stages joined with `|>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Pipeline {
    /// First element: a stage or a reference to a named result.
    pub head: Head,
    /// Stages after the head, in order; possibly empty.
    #[serde(
        serialize_with = "tagged::serialize_stages",
        deserialize_with = "tagged::deserialize_stages"
    )]
    #[schemars(with = "Vec<tagged::StageNode>")]
    pub stages: Vec<Stage>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Head of a pipeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "t", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Head {
    /// A command.
    Stage(Stage),
    /// A named result, `@recent`.
    Ref(Ref),
}

/// A command invocation: `filter size > 1mb`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Stage {
    /// Command name as written after correction: identifiers joined by `.`
    /// (`find`, `git.status`).
    pub name: String,
    /// Arguments in source order.
    pub args: Vec<Arg>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// An argument of a stage: positional (`20`) or named (`glob: "**/*.go"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Arg {
    /// Parameter name of a named argument; absent for a positional argument.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Argument value.
    pub value: Expr,
    /// Source range; covers the name and the value of a named argument.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Reference to a named result: `@recent`, `@recent.path`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The enclosing tagged union adds the member `t`, so the struct schema stays open.
#[schemars(extend("additionalProperties" = true))]
pub struct Ref {
    /// Name of the result, without `@`.
    pub name: String,
    /// Field path after the name; omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<String>,
    /// Source range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// An expression node.
///
/// The parser produces `text` for every quoted string, including paths,
/// globs, instants and keys, and `ident` for every bare identifier; the
/// binder types them by their place in the command signature. The `key` node
/// is a structured alternative to a key written as text, accepted from
/// producers that build trees directly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "t", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum Expr {
    /// Reference to a named result.
    Ref(Ref),
    /// Text, `"abc"` or `r"abc"`; the value after escape processing.
    Text {
        /// Text value.
        v: String,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Bytes, `b"abc\x00"`; the value after escape processing. The JSON form
    /// is standard base64.
    Bytes {
        /// Byte value.
        v: crate::value::Bytes,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Bare identifier: an enumeration value or a field name (`desc`, `size`).
    Ident {
        /// Identifier, `[a-z][a-z0-9_]*`.
        v: String,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Regular expression, `/oldName\(/i`.
    Regex {
        /// Pattern; `\/` of the written form is stored as `/`.
        v: String,
        /// Flags from `imsx` in this order, possibly empty.
        flags: String,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Integer, `40`.
    Int {
        /// Value.
        v: i64,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Number with a fraction, `3.5`.
    Num {
        /// Value.
        v: f64,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Size, `10mb`, in bytes.
    Size {
        /// Bytes.
        v: u64,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Duration, `30s`, in milliseconds.
    Dur {
        /// Milliseconds.
        v: u64,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// `true` or `false`.
    Bool {
        /// Value.
        v: bool,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// `null`.
    Null {
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Structured key in a document, an alternative to a key written as text.
    Key {
        /// Key segments; at least one.
        segs: Vec<KeySeg>,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// List, `["a", "b"]`.
    List {
        /// Elements in order.
        items: Vec<Expr>,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Map, `{replace: "a", with: "b"}`.
    Map {
        /// Entries in source order.
        entries: Vec<MapEntry>,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Spread of a list into the enclosing list, `...@recent.path`.
    Spread {
        /// Spread expression.
        x: Box<Expr>,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Field access, `file.size`.
    Field {
        /// Field name.
        name: String,
        /// Expression whose field is read; absent for a field of the current
        /// record.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        of: Option<Box<Expr>>,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Function call, `ago(1h)` or `scale(@n, factor: 2)`.
    Call {
        /// Function name.
        #[serde(rename = "fn")]
        function: String,
        /// Arguments in order.
        args: Vec<Expr>,
        /// Names of the last `names.len()` arguments, which are named; omitted when every argument is positional.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        names: Vec<String>,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Unary operation, `not hidden`.
    Un {
        /// Operator.
        op: UnOp,
        /// Operand.
        x: Box<Expr>,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Binary operation, `size > 1mb`.
    Bin {
        /// Operator.
        op: BinOp,
        /// Left operand.
        l: Box<Expr>,
        /// Right operand.
        r: Box<Expr>,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Inclusive integer range, `10..12`, `40..`, `..9`.
    Range {
        /// Lower bound; absent when open.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lo: Option<i64>,
        /// Upper bound; absent when open.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hi: Option<i64>,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
    /// Sub-pipeline, `(run […] |> assert exit_code: 0)`.
    Sub {
        /// The pipeline.
        #[serde(
            serialize_with = "tagged::serialize_pipeline",
            deserialize_with = "tagged::deserialize_pipeline"
        )]
        #[schemars(with = "tagged::PipelineNode")]
        p: Pipeline,
        /// Source range.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<Span>,
    },
}

/// Entry of a map expression.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MapEntry {
    /// Key: an identifier or text.
    pub k: String,
    /// Value.
    pub v: Expr,
    /// Source range, from the key to the end of the value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Segment of a structured key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
#[non_exhaustive]
pub enum KeySeg {
    /// Member name, `scripts`.
    Name(String),
    /// List index, `0`; a negative index counts from the end.
    Index(i64),
    /// Wildcard segment.
    Wild {
        /// The wildcard.
        wild: Wildcard,
    },
    /// Filter over list elements, `[?name == "x"]`.
    Filter {
        /// Condition evaluated on each element.
        filter: Box<Expr>,
    },
}

/// Wildcard of a key segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub enum Wildcard {
    /// `*`: every member or element of one level.
    #[serde(rename = "*")]
    Level,
    /// `**`: every member or element at any depth.
    #[serde(rename = "**")]
    Deep,
    /// `+`: a new element appended at the end of a list.
    #[serde(rename = "+")]
    Append,
}

/// Binary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[non_exhaustive]
pub enum BinOp {
    /// Equality, `==`.
    #[serde(rename = "==")]
    Eq,
    /// Inequality, `!=`.
    #[serde(rename = "!=")]
    Ne,
    /// Less than, `<`.
    #[serde(rename = "<")]
    Lt,
    /// Less than or equal, `<=`.
    #[serde(rename = "<=")]
    Le,
    /// Greater than, `>`.
    #[serde(rename = ">")]
    Gt,
    /// Greater than or equal, `>=`.
    #[serde(rename = ">=")]
    Ge,
    /// Regular expression match, `~`.
    #[serde(rename = "~")]
    Match,
    /// Regular expression non-match, `!~`.
    #[serde(rename = "!~")]
    NotMatch,
    /// Membership in a list or range, `in`.
    #[serde(rename = "in")]
    In,
    /// Logical conjunction, `and`.
    #[serde(rename = "and")]
    And,
    /// Logical disjunction, `or`.
    #[serde(rename = "or")]
    Or,
    /// Addition or text concatenation, `+`.
    #[serde(rename = "+")]
    Add,
    /// Subtraction, `-`.
    #[serde(rename = "-")]
    Sub,
    /// Multiplication, `*`.
    #[serde(rename = "*")]
    Mul,
    /// Division, `/`.
    #[serde(rename = "/")]
    Div,
}

impl BinOp {
    /// Returns the operator as written in program text.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Match => "~",
            Self::NotMatch => "!~",
            Self::In => "in",
            Self::And => "and",
            Self::Or => "or",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
        }
    }
}

impl fmt::Display for BinOp {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Unary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum UnOp {
    /// Logical negation, `not`.
    Not,
    /// Arithmetic negation, `-`.
    Neg,
}

impl UnOp {
    /// Returns the operator as written in program text.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Not => "not",
            Self::Neg => "-",
        }
    }
}

impl fmt::Display for UnOp {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whether the subtraction `left - right` was written as one word with a
/// hyphen, as `content-type` or `headers.content-type`: `right` is a word that
/// starts directly after the hyphen, and the hyphen directly follows `left`, a
/// word, a field or such a joined subtraction. The spans tell it; an
/// expression without spans is never joined.
#[must_use]
pub fn joined_by_hyphen(left: &Expr, right: &Expr) -> bool {
    let Expr::Ident {
        span: Some(right), ..
    } = right
    else {
        return false;
    };
    let (Expr::Ident {
        span: Some(left), ..
    }
    | Expr::Field {
        span: Some(left), ..
    }
    | Expr::Bin {
        op: BinOp::Sub,
        span: Some(left),
        ..
    }) = left
    else {
        return false;
    };
    left.end_line == right.line && left.end_column.checked_add(1) == Some(right.column)
}

/// Source range of a node, written as `[line, column, end_line, end_column]`.
///
/// Lines and columns start at 1; columns count Unicode scalar values. The end
/// position is exclusive: it is the position directly after the last
/// character of the node. Spans are informative and excluded from `ast_hash`.
///
/// # Examples
///
/// ```
/// use nurt_contracts::ast::Span;
///
/// let span: Span = serde_json::from_str("[1, 1, 1, 5]")?;
/// assert_eq!(span.end_column, 5);
/// assert!(serde_json::from_str::<Span>("[2, 1, 1, 9]").is_err());
/// # Ok::<(), serde_json::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "[u32; 4]", into = "[u32; 4]")]
pub struct Span {
    /// Line of the first character.
    pub line: u32,
    /// Column of the first character.
    pub column: u32,
    /// Line of the end position.
    pub end_line: u32,
    /// Column of the end position.
    pub end_column: u32,
}

/// Error for a span whose positions start at 0 or whose end precedes its
/// start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpanError(pub [u32; 4]);

impl fmt::Display for SpanError {
    /// Writes the value as text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid span {:?}: positions start at 1 and the end must not precede the start",
            self.0
        )
    }
}

impl std::error::Error for SpanError {}

impl TryFrom<[u32; 4]> for Span {
    type Error = SpanError;

    /// Converts the value into this type, reporting an error when it is invalid.
    fn try_from(raw: [u32; 4]) -> Result<Self, Self::Error> {
        let [line, column, end_line, end_column] = raw;
        let positive = raw.iter().all(|&position| position >= 1);
        let ordered = end_line > line || (end_line == line && end_column >= column);
        if positive && ordered {
            Ok(Self {
                line,
                column,
                end_line,
                end_column,
            })
        } else {
            Err(SpanError(raw))
        }
    }
}

impl From<Span> for [u32; 4] {
    /// Converts the value into this type.
    fn from(span: Span) -> Self {
        [span.line, span.column, span.end_line, span.end_column]
    }
}

impl JsonSchema for Span {
    /// Returns the name of the schema of the type.
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("Span")
    }

    /// Returns the JSON schema of the type.
    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "[line, column, end_line, end_column]; 1-based, end exclusive",
            "type": "array",
            "items": { "type": "integer", "minimum": 1 },
            "minItems": 4,
            "maxItems": 4
        })
    }
}

/// Returns the hash form of a tree document: the document without the member
/// `meta` of the root object and without the member `span` of every object.
///
/// Map entries are objects with the members `k` and `v`, so removing members
/// by name never touches user data. `ast_hash` is computed from the hash
/// form: `"sha256:"` ([`AST_HASH_PREFIX`]) followed by the lowercase hex
/// SHA-256 digest of the RFC 8785 (JCS) canonical JSON of the form, encoded
/// in UTF-8, taken from the JSON produced by serializing the typed tree. The
/// report and the log use `ast_hash` of the bound tree.
///
/// # Examples
///
/// ```
/// use nurt_contracts::ast::strip_for_hash;
/// use serde_json::json;
///
/// let tree = json!({
///     "nurt": "1.0",
///     "meta": {"session": "s-1"},
///     "program": {"statements": [{
///         "t": "pipeline",
///         "head": {"t": "stage", "name": "count", "args": [], "span": [1, 1, 1, 6]},
///         "stages": [],
///         "span": [1, 1, 1, 6]
///     }]}
/// });
/// let expected = json!({
///     "nurt": "1.0",
///     "program": {"statements": [{
///         "t": "pipeline",
///         "head": {"t": "stage", "name": "count", "args": []},
///         "stages": []
///     }]}
/// });
/// assert_eq!(strip_for_hash(&tree), expected);
/// ```
/// The example shows the use of `strip_for_hash`.
#[must_use]
pub fn strip_for_hash(document: &serde_json::Value) -> serde_json::Value {
    match document {
        serde_json::Value::Object(members) => serde_json::Value::Object(
            members
                .iter()
                .filter(|(name, _)| name.as_str() != META_MEMBER && name.as_str() != SPAN_MEMBER)
                .map(|(name, value)| (name.clone(), strip_spans(value)))
                .collect(),
        ),
        other => strip_spans(other),
    }
}

/// Root member excluded from the hash form.
const META_MEMBER: &str = "meta";

/// Member excluded from every object of the hash form.
const SPAN_MEMBER: &str = "span";

/// Returns a copy of the value without the spans.
fn strip_spans(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(members) => serde_json::Value::Object(
            members
                .iter()
                .filter(|(name, _)| name.as_str() != SPAN_MEMBER)
                .map(|(name, value)| (name.clone(), strip_spans(value)))
                .collect(),
        ),
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(strip_spans).collect())
        }
        other => other.clone(),
    }
}

/// Serialization of pipelines and stages that appear outside a tagged
/// union but still carry their member `"t"`.
mod tagged {
    use schemars::JsonSchema;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{Pipeline, Stage};

    #[derive(Serialize)]
    #[serde(tag = "t", rename_all = "snake_case")]
    enum PipelineRef<'a> {
        Pipeline(&'a Pipeline),
    }

    #[derive(Deserialize, JsonSchema)]
    #[serde(tag = "t", rename_all = "snake_case")]
    pub(super) enum PipelineNode {
        Pipeline(Pipeline),
    }

    #[derive(Serialize)]
    #[serde(tag = "t", rename_all = "snake_case")]
    enum StageRef<'a> {
        Stage(&'a Stage),
    }

    #[derive(Deserialize, JsonSchema)]
    #[serde(tag = "t", rename_all = "snake_case")]
    pub(super) enum StageNode {
        Stage(Stage),
    }

    /// Serializes the pipeline of the syntax tree.
    pub(super) fn serialize_pipeline<S: Serializer>(
        pipeline: &Pipeline,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        PipelineRef::Pipeline(pipeline).serialize(serializer)
    }

    pub(super) fn deserialize_pipeline<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Pipeline, D::Error> {
        let PipelineNode::Pipeline(pipeline) = PipelineNode::deserialize(deserializer)?;
        Ok(pipeline)
    }

    /// Serializes the stages of the syntax tree.
    pub(super) fn serialize_stages<S: Serializer>(
        stages: &[Stage],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(stages.iter().map(StageRef::Stage))
    }

    pub(super) fn deserialize_stages<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<Stage>, D::Error> {
        let nodes = Vec::<StageNode>::deserialize(deserializer)?;
        Ok(nodes
            .into_iter()
            .map(|StageNode::Stage(stage)| stage)
            .collect())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
