// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-syntax::validate
// Responsibility:   Invariants of syntax tree documents beyond the Rust types.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Invariants of syntax tree documents beyond the Rust types.
//!
//! The types of `nurt_contracts::ast` and `nurt_contracts::bound` accept some
//! documents that the published schemas reject (identifier patterns, integer
//! ranges, regular expression flags, an empty program) and cannot express the
//! rules that a JSON Schema cannot express either: unique map keys and
//! parameter names, the position of `spread`, the order of phases in a bound
//! pipeline and the agreement of `effect` with `phase`. [`validate_surface`]
//! and [`validate_bound`] check these rules on a typed tree;
//! [`check_members`] finds members of a received document that the typed tree
//! does not keep. Every failure has the code `E_AST_SCHEMA` and the JSON
//! Pointer (RFC 6901) of the offending value.
//!
//! The nesting depth of a document is the number of JSON values on the path
//! from the root to its deepest value, the root being at depth 1. A document
//! deeper than [`MAX_DEPTH`] is rejected before any deeper node is visited.

// `SyntaxError` is the error type shared by every module of the crate; its
// layout is defined with the parser diagnostics, not per module.
#![allow(clippy::result_large_err)]

use std::collections::HashSet;

use nurt_contracts::ast::{
    Arg, AstDocument, Expr, Head, KeySeg, Meta, Param, Pipeline, Ref, Span, Stage, Statement,
};
use nurt_contracts::bound::{
    BoundArg, BoundDocument, BoundEach, BoundExpr, BoundHead, BoundParam, BoundPipeline, BoundRef,
    BoundStage, BoundStatement, Phase,
};
use nurt_contracts::kinds::EffectKind;
use serde_json::Value;

use crate::error::SyntaxError;
use crate::lex::{KEYWORDS, MAX_IDENTIFIER_LEN};

/// Largest admissible nesting depth of a tree document.
pub const MAX_DEPTH: usize = 128;

/// Largest magnitude of an integer in a tree document, 2^53 - 1: the range
/// that canonical JSON (RFC 8785) represents exactly.
pub const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;

/// Version member values of a supported major version: `1.MINOR`.
const MAJOR_PREFIX: &str = "1.";

/// Characters of regular expression flags in canonical order.
const REGEX_FLAGS: &str = "imsx";

/// Largest number of segments of a bound command name: a group and a command.
const MAX_BOUND_NAME_SEGMENTS: usize = 2;

/// Largest length of a command name in bytes: two identifiers and a `.`.
const MAX_COMMAND_NAME_LEN: usize = 2 * MAX_IDENTIFIER_LEN + 1;

/// Members omitted by the typed tree when they hold their default value.
const NORMALIZED_MEMBERS: [(&str, NormalizedDefault); 3] = [
    ("fields", NormalizedDefault::EmptyArray),
    ("waits", NormalizedDefault::False),
    ("default", NormalizedDefault::False),
];

const DEPTH_MESSAGE: &str = "nesting deeper than 128 levels; flatten the document";

type Checked = Result<(), SyntaxError>;

#[derive(Clone, Copy)]
enum NormalizedDefault {
    EmptyArray,
    False,
}

impl NormalizedDefault {
    /// Reports whether the value matches the rule.
    fn matches(self, value: &Value) -> bool {
        match self {
            Self::EmptyArray => value.as_array().is_some_and(Vec::is_empty),
            Self::False => value == &Value::Bool(false),
        }
    }
}

/// Returns the error of a violated tree rule; [`SyntaxError::found`] holds the
/// JSON Pointer of the offending value, empty for the whole document.
pub(crate) fn violation(pointer: &str, message: impl Into<String>) -> SyntaxError {
    SyntaxError::ast_schema(message).with_found(pointer)
}

/// Escapes a member name for a JSON Pointer (RFC 6901, section 3).
pub(crate) fn escape_pointer_segment(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}

/// Position of a value in a document: its JSON Pointer and its depth.
#[derive(Debug, Clone)]
struct Place {
    pointer: String,
    level: usize,
}

impl Place {
    /// Creates the place of the root.
    fn root() -> Self {
        Self {
            pointer: String::new(),
            level: 1,
        }
    }

    /// Returns the place of the member.
    fn member(&self, name: &str) -> Self {
        Self {
            pointer: format!("{}/{name}", self.pointer),
            level: self.level + 1,
        }
    }

    /// Returns the place of the item at the index.
    fn index(&self, index: usize) -> Self {
        Self {
            pointer: format!("{}/{index}", self.pointer),
            level: self.level + 1,
        }
    }

    /// Builds the error at the place.
    fn fail(&self, message: impl Into<String>) -> SyntaxError {
        violation(&self.pointer, message)
    }

    /// Returns success when the condition holds, otherwise an error.
    fn ensure(&self, condition: bool, message: &str) -> Checked {
        if condition {
            Ok(())
        } else {
            Err(self.fail(message))
        }
    }

    /// Checks the depth of an object at this place whose members are scalars,
    /// arrays checked separately, or a span (an array of integers).
    fn object(&self, span: Option<&Span>) -> Checked {
        let below = if span.is_some() { 2 } else { 1 };
        self.ensure(self.level + below <= MAX_DEPTH, DEPTH_MESSAGE)
    }
}

/// Validates a surface tree.
///
/// # Errors
///
/// Returns `E_AST_SCHEMA` with the JSON Pointer of the first violation in
/// document order.
///
/// # Examples
///
/// ```
/// use nurt_contracts::ast::AstDocument;
/// use nurt_syntax::validate::validate_surface;
///
/// let document: AstDocument = serde_json::from_str(
///     r#"{"nurt":"1.0","program":{"statements":[{"t":"pipeline",
///         "head":{"t":"stage","name":"first","args":[{"value":{"t":"int","v":-1}}]},
///         "stages":[]}]}}"#,
/// )?;
/// assert!(validate_surface(&document).is_err());
/// # Ok::<(), serde_json::Error>(())
/// ```
/// The example shows the use of `validate_surface`.
pub fn validate_surface(document: &AstDocument) -> Result<(), SyntaxError> {
    let root = Place::root();
    version(&root.member("nurt"), &document.nurt)?;
    if let Some(meta) = &document.meta {
        free_form(&root.member("meta"), meta)?;
    }
    let statements = root.member("program").member("statements");
    statements.ensure(
        !document.program.statements.is_empty(),
        "a program must contain at least one statement",
    )?;
    for (index, statement) in document.program.statements.iter().enumerate() {
        surface_statement(&statements.index(index), statement)?;
    }
    Ok(())
}

/// Position of the first statement whose JSON form is deeper than
/// [`MAX_DEPTH`], measured as the surface decoders measure it.
///
/// Only the depth is judged: any other violation is left to
/// [`validate_surface`].
pub(crate) fn first_statement_too_deep(document: &AstDocument) -> Option<usize> {
    let statements = Place::root().member("program").member("statements");
    document
        .program
        .statements
        .iter()
        .enumerate()
        .position(|(index, statement)| {
            surface_statement(&statements.index(index), statement)
                .is_err_and(|error| error.data().message == DEPTH_MESSAGE)
        })
}

/// Checks a statement of the surface form.
fn surface_statement(place: &Place, statement: &Statement) -> Checked {
    match statement {
        Statement::Let(binding) => {
            place.object(binding.span.as_ref())?;
            name(&place.member("name"), &binding.name)?;
            surface_pipeline(&place.member("value"), &binding.value)
        }
        Statement::Pipeline(pipeline) => surface_pipeline(place, pipeline),
        Statement::When(construct) => {
            place.object(construct.span.as_ref())?;
            let branches = place.member("branches");
            branches.ensure(
                !construct.branches.is_empty(),
                "a `when` has at least one branch",
            )?;
            for (index, branch) in construct.branches.iter().enumerate() {
                let at = branches.index(index);
                at.object(branch.span.as_ref())?;
                surface_expr(&at.member("cond"), &branch.cond, false)?;
                surface_block(&at.member("body"), &branch.body)?;
            }
            match &construct.otherwise {
                Some(body) => surface_block(&place.member("otherwise"), body),
                None => Ok(()),
            }
        }
        Statement::Each(construct) => {
            place.object(construct.span.as_ref())?;
            name(&place.member("name"), &construct.name)?;
            surface_expr(&place.member("source"), &construct.source, false)?;
            surface_options(&place.member("options"), &construct.options)?;
            surface_block(&place.member("body"), &construct.body)
        }
        Statement::Repeat(construct) => {
            place.object(construct.span.as_ref())?;
            surface_options(&place.member("options"), &construct.options)?;
            surface_block(&place.member("body"), &construct.body)
        }
        Statement::While(construct) => {
            place.object(construct.span.as_ref())?;
            surface_expr(&place.member("cond"), &construct.cond, false)?;
            surface_options(&place.member("options"), &construct.options)?;
            surface_block(&place.member("body"), &construct.body)
        }
        Statement::Break(jump) | Statement::Continue(jump) => place.object(jump.span.as_ref()),
        Statement::Steps(construct) => {
            place.object(construct.span.as_ref())?;
            surface_block(&place.member("body"), &construct.body)
        }
        Statement::Define(construct) => {
            place.object(construct.span.as_ref())?;
            name(&place.member("name"), &construct.name)?;
            surface_params(&place.member("params"), &construct.params)?;
            if let Some(returns) = &construct.returns {
                place
                    .member("returns")
                    .ensure(!returns.is_empty(), "the type of the result is not empty")?;
            }
            surface_block(&place.member("body"), &construct.body)
        }
        Statement::Params(construct) => {
            place.object(construct.span.as_ref())?;
            let params = place.member("params");
            params.ensure(
                !construct.params.is_empty(),
                "`params` declares at least one parameter",
            )?;
            surface_params(&params, &construct.params)
        }
        Statement::Try(construct) => {
            place.object(construct.span.as_ref())?;
            place.ensure(
                construct.on_error.is_some() || construct.finally.is_some(),
                "a `try` has an `on_error` handler or a `finally` block",
            )?;
            surface_block(&place.member("body"), &construct.body)?;
            if let Some(handler) = &construct.on_error {
                let at = place.member("on_error");
                at.object(handler.span.as_ref())?;
                if let Some(bound) = &handler.name {
                    name(&at.member("name"), bound)?;
                }
                surface_block(&at.member("body"), &handler.body)?;
            }
            match &construct.finally {
                Some(body) => surface_block(&place.member("finally"), body),
                None => Ok(()),
            }
        }
        Statement::OnExit(construct) => {
            place.object(construct.span.as_ref())?;
            surface_block(&place.member("body"), &construct.body)
        }
        Statement::OnSignal(construct) => {
            place.object(construct.span.as_ref())?;
            name(&place.member("signal"), &construct.signal)?;
            surface_block(&place.member("body"), &construct.body)
        }
        Statement::Return(construct) => {
            place.object(construct.span.as_ref())?;
            match &construct.value {
                Some(value) => surface_expr(&place.member("value"), value, false),
                None => Ok(()),
            }
        }
        Statement::Exit(construct) => {
            place.object(construct.span.as_ref())?;
            match &construct.code {
                Some(code) => surface_expr(&place.member("code"), code, false),
                None => Ok(()),
            }
        }
        Statement::Import(construct) => {
            place.object(construct.span.as_ref())?;
            place
                .member("path")
                .ensure(!construct.path.is_empty(), "an `import` names a file")?;
            for (index, imported) in construct.names.iter().enumerate() {
                name(&place.member("names").index(index), imported)?;
            }
            Ok(())
        }
        Statement::With(construct) => {
            place.object(construct.span.as_ref())?;
            surface_options(&place.member("options"), &construct.options)?;
            surface_block(&place.member("body"), &construct.body)
        }
        Statement::Chain(construct) => {
            place.object(construct.span.as_ref())?;
            let items = place.member("items");
            items.ensure(
                construct.items.len() >= 2,
                "a chain joins at least two statements",
            )?;
            place.member("ops").ensure(
                construct.ops.len() + 1 == construct.items.len(),
                "a chain has one connector fewer than statements",
            )?;
            for (index, item) in construct.items.iter().enumerate() {
                let at = items.index(index);
                at.ensure(
                    matches!(
                        item,
                        Statement::Pipeline(_)
                            | Statement::Break(_)
                            | Statement::Continue(_)
                            | Statement::Return(_)
                            | Statement::Exit(_)
                    ),
                    "a chain joins pipelines, `break`, `continue`, `return` and `exit`",
                )?;
                surface_statement(&at, item)?;
            }
            Ok(())
        }
        _ => Err(place.fail("unsupported statement kind")),
    }
}

/// Checks a block of the surface form.
fn surface_block(place: &Place, body: &[Statement]) -> Checked {
    place.ensure(
        !body.is_empty(),
        "a block must contain at least one statement",
    )?;
    for (index, statement) in body.iter().enumerate() {
        surface_statement(&place.index(index), statement)?;
    }
    Ok(())
}

/// Checks the options of the surface form.
fn surface_options(place: &Place, options: &[Arg]) -> Checked {
    for (index, option) in options.iter().enumerate() {
        let at = place.index(index);
        at.object(option.span.as_ref())?;
        let Some(option_name) = &option.name else {
            return Err(at.fail("an option of a construct has a name"));
        };
        identifier(&at.member("name"), option_name)?;
        surface_expr(&at.member("value"), &option.value, false)?;
    }
    Ok(())
}

/// Checks the parameters of the surface form.
fn surface_params(place: &Place, params: &[Param]) -> Checked {
    let mut seen = HashSet::new();
    for (index, param) in params.iter().enumerate() {
        let at = place.index(index);
        at.object(param.span.as_ref())?;
        identifier(&at.member("name"), &param.name)?;
        at.member("name").ensure(
            seen.insert(param.name.as_str()),
            "a parameter name is declared once",
        )?;
        at.member("type")
            .ensure(!param.ty.is_empty(), "a parameter has a type")?;
        if let Some(default) = &param.default {
            surface_expr(&at.member("default"), default, false)?;
        }
    }
    Ok(())
}

/// Checks a pipeline of the surface form.
fn surface_pipeline(place: &Place, pipeline: &Pipeline) -> Checked {
    place.object(pipeline.span.as_ref())?;
    let head = place.member("head");
    match &pipeline.head {
        Head::Stage(stage) => surface_stage(&head, stage)?,
        Head::Ref(reference) => surface_ref(&head, reference)?,
        _ => return Err(head.fail("unsupported pipeline head kind")),
    }
    let stages = place.member("stages");
    for (index, stage) in pipeline.stages.iter().enumerate() {
        surface_stage(&stages.index(index), stage)?;
    }
    Ok(())
}

/// Checks a stage of the surface form.
fn surface_stage(place: &Place, stage: &Stage) -> Checked {
    place.object(stage.span.as_ref())?;
    surface_command_name(&place.member("name"), &stage.name)?;
    let args = place.member("args");
    for (index, arg) in stage.args.iter().enumerate() {
        let arg_place = args.index(index);
        arg_place.object(arg.span.as_ref())?;
        if let Some(name) = &arg.name {
            identifier(&arg_place.member("name"), name)?;
        }
        surface_expr(&arg_place.member("value"), &arg.value, false)?;
    }
    Ok(())
}

/// Checks a reference of the surface form.
fn surface_ref(place: &Place, reference: &Ref) -> Checked {
    place.object(reference.span.as_ref())?;
    reference_names(place, &reference.name, &reference.fields)
}

/// Checks an expression of the surface tree at `place` and returns the first node that the tree of its layer does not allow.
fn surface_expr(place: &Place, expr: &Expr, list_item: bool) -> Checked {
    match expr {
        Expr::Ref(reference) => surface_ref(place, reference),
        Expr::Text { span, .. }
        | Expr::Bytes { span, .. }
        | Expr::Bool { span, .. }
        | Expr::Null { span } => place.object(span.as_ref()),
        Expr::Ident { v, span } => {
            place.object(span.as_ref())?;
            name(&place.member("v"), v)
        }
        Expr::Regex { v, flags, span } => {
            place.object(span.as_ref())?;
            non_empty(&place.member("v"), v, EMPTY_PATTERN_MESSAGE)?;
            regex_flags(&place.member("flags"), flags)
        }
        Expr::Int { v, span } => {
            place.object(span.as_ref())?;
            integer(&place.member("v"), *v, 0)
        }
        Expr::Num { v, span } => {
            place.object(span.as_ref())?;
            non_negative(&place.member("v"), *v)
        }
        Expr::Size { v, span } | Expr::Dur { v, span } => {
            place.object(span.as_ref())?;
            unsigned(&place.member("v"), *v)
        }
        Expr::Range { lo, hi, span } => {
            place.object(span.as_ref())?;
            range(place, *lo, *hi, 0)
        }
        Expr::Key { segs, span } => surface_key(place, segs, span.as_ref()),
        _ => surface_composite(place, expr, list_item),
    }
}

/// Checks a composite expression of the surface form.
fn surface_composite(place: &Place, expr: &Expr, list_item: bool) -> Checked {
    match expr {
        Expr::List { items, span } => {
            place.object(span.as_ref())?;
            let items_place = place.member("items");
            items
                .iter()
                .enumerate()
                .try_for_each(|(index, item)| surface_expr(&items_place.index(index), item, true))
        }
        Expr::Map { entries, span } => {
            place.object(span.as_ref())?;
            let entries_place = place.member("entries");
            let mut keys = HashSet::new();
            for (index, entry) in entries.iter().enumerate() {
                let entry_place = entries_place.index(index);
                entry_place.object(None)?;
                unique(
                    &entry_place.member("k"),
                    &mut keys,
                    &entry.k,
                    MAP_KEY_MESSAGE,
                )?;
                surface_expr(&entry_place.member("v"), &entry.v, false)?;
            }
            Ok(())
        }
        Expr::Spread { x, span } => {
            place.object(span.as_ref())?;
            place.ensure(list_item, SPREAD_MESSAGE)?;
            surface_expr(&place.member("x"), x, false)
        }
        Expr::Sub { p, span } => {
            place.object(span.as_ref())?;
            surface_pipeline(&place.member("p"), p)
        }
        _ => surface_operation(place, expr),
    }
}

/// Checks an operation of the surface form.
fn surface_operation(place: &Place, expr: &Expr) -> Checked {
    match expr {
        Expr::Field { name, of, span } => {
            place.object(span.as_ref())?;
            identifier(&place.member("name"), name)?;
            of.as_deref()
                .map_or(Ok(()), |of| surface_expr(&place.member("of"), of, false))
        }
        Expr::Call {
            function,
            args,
            names,
            span,
        } => {
            place.object(span.as_ref())?;
            identifier(&place.member("fn"), function)?;
            let args_place = place.member("args");
            args.iter()
                .enumerate()
                .try_for_each(|(index, arg)| surface_expr(&args_place.index(index), arg, false))?;
            let names_place = place.member("names");
            names_place.ensure(
                names.len() <= args.len(),
                "a call cannot have more argument names than arguments",
            )?;
            let mut seen = HashSet::new();
            for (index, name) in names.iter().enumerate() {
                let name_place = names_place.index(index);
                identifier(&name_place, name)?;
                unique(
                    &name_place,
                    &mut seen,
                    name,
                    "an argument name is given twice; name each argument once",
                )?;
            }
            Ok(())
        }
        Expr::Un { x, span, .. } => {
            place.object(span.as_ref())?;
            surface_expr(&place.member("x"), x, false)
        }
        Expr::Bin { l, r, span, .. } => {
            place.object(span.as_ref())?;
            surface_expr(&place.member("l"), l, false)?;
            surface_expr(&place.member("r"), r, false)
        }
        _ => Err(place.fail("unsupported node kind")),
    }
}

/// Checks a key of the surface form.
fn surface_key(place: &Place, segs: &[KeySeg], span: Option<&Span>) -> Checked {
    place.object(span)?;
    let segs_place = place.member("segs");
    segs_place.ensure(!segs.is_empty(), "a key must have at least one segment")?;
    for (index, seg) in segs.iter().enumerate() {
        let seg_place = segs_place.index(index);
        match seg {
            KeySeg::Name(_) => {}
            KeySeg::Index(value) => integer(&seg_place, *value, -MAX_SAFE_INTEGER)?,
            KeySeg::Wild { .. } => seg_place.object(None)?,
            KeySeg::Filter { filter } => {
                seg_place.object(None)?;
                surface_expr(&seg_place.member("filter"), filter, false)?;
            }
            _ => return Err(seg_place.fail("unsupported key segment kind")),
        }
    }
    Ok(())
}

/// Validates a bound tree.
///
/// Besides the value rules shared with the surface tree, the function checks
/// the phases of every pipeline: the head stage has the phase `source`,
/// `mutate` or `run`; stages of the phases `transform` and `check` precede the
/// single stage of the phase `mutate` or `run`; stages of the phase `after`
/// follow it; a stage of the phase `verify` is the last one and follows the
/// effect; the pipeline of a `let` has no effect. Stages of every phase other
/// than `mutate` and `run` have the effect `read`; stages of these two phases
/// have another effect.
///
/// # Errors
///
/// Returns `E_AST_SCHEMA` with the JSON Pointer of the first violation in
/// document order.
pub fn validate_bound(document: &BoundDocument) -> Result<(), SyntaxError> {
    let root = Place::root();
    version(&root.member("nurt"), &document.nurt)?;
    version(&root.member("bound"), &document.bound)?;
    root.member("catalog_rev").ensure(
        !document.catalog_rev.is_empty(),
        "the catalog revision must not be empty",
    )?;
    root.member("corr_rev").ensure(
        !document.corr_rev.is_empty(),
        "the correction tables revision must not be empty",
    )?;
    if let Some(meta) = &document.meta {
        free_form(&root.member("meta"), meta)?;
    }
    let statements = root.member("program").member("statements");
    statements.ensure(
        !document.program.statements.is_empty(),
        "a program must contain at least one statement",
    )?;
    for (index, statement) in document.program.statements.iter().enumerate() {
        bound_statement(&statements.index(index), statement)?;
    }
    Ok(())
}

/// Checks a statement of the bound form.
fn bound_statement(place: &Place, statement: &BoundStatement) -> Checked {
    bound_statement_in(place, statement, false)
}

/// Checks an `each` construct.
fn bound_each(place: &Place, construct: &BoundEach) -> Checked {
    place.object(construct.span.as_ref())?;
    name(&place.member("name"), &construct.name)?;
    bound_expr(&place.member("source"), &construct.source, false)?;
    if let Some(parallel) = construct.parallel {
        place
            .member("parallel")
            .ensure(parallel >= 1, "`parallel` is at least 1")?;
    }
    if let Some(step) = construct.step {
        place
            .member("step")
            .ensure(step >= 1, "`step` is at least 1")?;
    }
    bound_block(&place.member("body"), &construct.body)
}

/// Checks a statement; `nested` is set inside the block of a construct, where
/// a `let` may hold a change.
fn bound_statement_in(place: &Place, statement: &BoundStatement, nested: bool) -> Checked {
    match statement {
        BoundStatement::Let(binding) => {
            place.object(binding.span.as_ref())?;
            name(&place.member("name"), &binding.name)?;
            let value = place.member("value");
            let position = bound_pipeline(&value, &binding.value)?;
            value.ensure(
                nested || position == Position::BeforeEffect,
                "the pipeline of a `let` must not contain an effect; move the effect to a pipeline statement",
            )
        }
        BoundStatement::Pipeline(pipeline) => bound_pipeline(place, pipeline).map(drop),
        BoundStatement::When(construct) => {
            place.object(construct.span.as_ref())?;
            let branches = place.member("branches");
            branches.ensure(
                !construct.branches.is_empty(),
                "a `when` has at least one branch",
            )?;
            for (index, branch) in construct.branches.iter().enumerate() {
                let at = branches.index(index);
                at.object(branch.span.as_ref())?;
                bound_expr(&at.member("cond"), &branch.cond, false)?;
                bound_block(&at.member("body"), &branch.body)?;
            }
            match &construct.otherwise {
                Some(body) => bound_block(&place.member("otherwise"), body),
                None => Ok(()),
            }
        }
        BoundStatement::Each(construct) => bound_each(place, construct),
        BoundStatement::Repeat(construct) => {
            place.object(construct.span.as_ref())?;
            bound_expr(&place.member("until"), &construct.until, false)?;
            bound_block(&place.member("body"), &construct.body)
        }
        BoundStatement::While(construct) => {
            place.object(construct.span.as_ref())?;
            bound_expr(&place.member("cond"), &construct.cond, false)?;
            bound_block(&place.member("body"), &construct.body)
        }
        BoundStatement::Break(jump) | BoundStatement::Continue(jump) => {
            place.object(jump.span.as_ref())
        }
        BoundStatement::Steps(construct) => {
            place.object(construct.span.as_ref())?;
            bound_block(&place.member("body"), &construct.body)?;
            match &construct.verify {
                Some(verify) => {
                    let at = place.member("verify");
                    bound_stage(&at, verify)?;
                    at.member("phase").ensure(
                        verify.phase == Phase::Verify && verify.name == "verify",
                        "the stage that ends a `steps` block is `verify` with the phase `verify`",
                    )
                }
                None => Ok(()),
            }
        }
        BoundStatement::Define(construct) => {
            place.object(construct.span.as_ref())?;
            name(&place.member("name"), &construct.name)?;
            bound_params(&place.member("params"), &construct.params)?;
            if let Some(returns) = &construct.returns {
                place
                    .member("returns")
                    .ensure(!returns.is_empty(), "the type of the result is not empty")?;
            }
            bound_block(&place.member("body"), &construct.body)
        }
        BoundStatement::Params(construct) => {
            place.object(construct.span.as_ref())?;
            let params = place.member("params");
            params.ensure(
                !construct.params.is_empty(),
                "`params` declares at least one parameter",
            )?;
            bound_params(&params, &construct.params)
        }
        BoundStatement::Try(construct) => {
            place.object(construct.span.as_ref())?;
            place.ensure(
                construct.on_error.is_some() || construct.finally.is_some(),
                "a `try` has an `on_error` handler or a `finally` block",
            )?;
            bound_block(&place.member("body"), &construct.body)?;
            if let Some(handler) = &construct.on_error {
                let at = place.member("on_error");
                at.object(handler.span.as_ref())?;
                if let Some(bound) = &handler.name {
                    name(&at.member("name"), bound)?;
                }
                bound_block(&at.member("body"), &handler.body)?;
            }
            match &construct.finally {
                Some(body) => bound_block(&place.member("finally"), body),
                None => Ok(()),
            }
        }
        BoundStatement::OnExit(construct) => {
            place.object(construct.span.as_ref())?;
            bound_block(&place.member("body"), &construct.body)
        }
        BoundStatement::OnSignal(construct) => {
            place.object(construct.span.as_ref())?;
            name(&place.member("signal"), &construct.signal)?;
            bound_block(&place.member("body"), &construct.body)
        }
        BoundStatement::Return(construct) => {
            place.object(construct.span.as_ref())?;
            match &construct.value {
                Some(value) => bound_expr(&place.member("value"), value, false),
                None => Ok(()),
            }
        }
        BoundStatement::Exit(construct) => {
            place.object(construct.span.as_ref())?;
            match &construct.code {
                Some(code) => bound_expr(&place.member("code"), code, false),
                None => Ok(()),
            }
        }
        BoundStatement::With(construct) => {
            place.object(construct.span.as_ref())?;
            place.ensure(
                construct.cwd.is_some() || construct.env.is_some() || construct.trace.is_some(),
                "a `with` sets `cwd`, `env`, `trace` or several of them",
            )?;
            if let Some(cwd) = &construct.cwd {
                bound_expr(&place.member("cwd"), cwd, false)?;
            }
            if let Some(env) = &construct.env {
                bound_expr(&place.member("env"), env, false)?;
            }
            bound_block(&place.member("body"), &construct.body)
        }
        BoundStatement::Chain(construct) => {
            place.object(construct.span.as_ref())?;
            let items = place.member("items");
            items.ensure(
                construct.items.len() >= 2,
                "a chain joins at least two statements",
            )?;
            place.member("ops").ensure(
                construct.ops.len() + 1 == construct.items.len(),
                "a chain has one connector fewer than statements",
            )?;
            for (index, item) in construct.items.iter().enumerate() {
                let at = items.index(index);
                at.ensure(
                    matches!(
                        item,
                        BoundStatement::Pipeline(_)
                            | BoundStatement::Break(_)
                            | BoundStatement::Continue(_)
                            | BoundStatement::Return(_)
                            | BoundStatement::Exit(_)
                    ),
                    "a chain joins pipelines, `break`, `continue`, `return` and `exit`",
                )?;
                bound_statement_in(&at, item, true)?;
            }
            Ok(())
        }
        _ => Err(place.fail("unsupported statement kind")),
    }
}

/// Checks a block of the bound form.
fn bound_block(place: &Place, body: &[BoundStatement]) -> Checked {
    place.ensure(
        !body.is_empty(),
        "a block must contain at least one statement",
    )?;
    for (index, statement) in body.iter().enumerate() {
        bound_statement_in(&place.index(index), statement, true)?;
    }
    Ok(())
}

/// Checks the parameters of the bound form.
fn bound_params(place: &Place, params: &[BoundParam]) -> Checked {
    let mut seen = HashSet::new();
    for (index, param) in params.iter().enumerate() {
        let at = place.index(index);
        at.object(None)?;
        identifier(&at.member("name"), &param.name)?;
        unique(
            &at.member("name"),
            &mut seen,
            &param.name,
            "duplicate parameter; declare each name once",
        )?;
        at.member("type")
            .ensure(!param.ty.is_empty(), "a parameter has a type")?;
        if let Some(default) = &param.default {
            bound_expr(&at.member("default"), default, false)?;
        }
    }
    Ok(())
}

/// Checks the arguments of the bound form.
fn bound_args(place: &Place, args: &[BoundArg]) -> Checked {
    let mut names = HashSet::new();
    for (index, arg) in args.iter().enumerate() {
        let at = place.index(index);
        at.object(arg.span.as_ref())?;
        identifier(&at.member("name"), &arg.name)?;
        unique(
            &at.member("name"),
            &mut names,
            &arg.name,
            "duplicate parameter; keep a single argument per parameter",
        )?;
        bound_expr(&at.member("value"), &arg.value, false)?;
    }
    Ok(())
}

/// Position in a pipeline relative to its effect stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Position {
    BeforeEffect,
    AfterEffect,
    Verified,
}

/// Checks a pipeline of the bound form and returns its position.
fn bound_pipeline(place: &Place, pipeline: &BoundPipeline) -> Result<Position, SyntaxError> {
    place.object(pipeline.span.as_ref())?;
    let head = place.member("head");
    let mut position = match &pipeline.head {
        BoundHead::Stage(stage) => {
            bound_stage(&head, stage)?;
            match stage.phase {
                Phase::Source => Position::BeforeEffect,
                Phase::Mutate | Phase::Run => Position::AfterEffect,
                _ => {
                    return Err(head
                        .member("phase")
                        .fail("a head stage must have the phase `source`, `mutate` or `run`"));
                }
            }
        }
        BoundHead::Ref(reference) => {
            head.object(None)?;
            bound_ref(&head, reference)?;
            Position::BeforeEffect
        }
        BoundHead::Call(call) => {
            head.object(call.span.as_ref())?;
            name(&head.member("name"), &call.name)?;
            bound_args(&head.member("args"), &call.args)?;
            Position::BeforeEffect
        }
        _ => return Err(head.fail("unsupported pipeline head kind")),
    };
    let stages = place.member("stages");
    for (index, stage) in pipeline.stages.iter().enumerate() {
        let stage_place = stages.index(index);
        bound_stage(&stage_place, stage)?;
        position = next_position(&stage_place, position, stage.phase)?;
    }
    Ok(position)
}

/// Returns the position after the phase.
fn next_position(place: &Place, position: Position, phase: Phase) -> Result<Position, SyntaxError> {
    match (position, phase) {
        (Position::BeforeEffect, Phase::Transform | Phase::Check) => Ok(Position::BeforeEffect),
        (Position::BeforeEffect, Phase::Mutate | Phase::Run) => Ok(Position::AfterEffect),
        (Position::AfterEffect, Phase::After) => Ok(Position::AfterEffect),
        (Position::AfterEffect, Phase::Verify) => Ok(Position::Verified),
        _ => Err(place.member("phase").fail(
            "the phase is not admissible at this position; a pipeline has at most one \
             `mutate` or `run` stage, `after` stages follow it and `verify` is the last stage",
        )),
    }
}

/// Reports whether the effect of the stage matches its phase.
fn effect_matches_phase(stage: &BoundStage) -> bool {
    if stage.phase.is_effect() {
        stage.effect != EffectKind::Read
    } else {
        stage.effect == EffectKind::Read
    }
}

/// Checks a stage of the bound form.
fn bound_stage(place: &Place, stage: &BoundStage) -> Checked {
    place.object(stage.span.as_ref())?;
    bound_command_name(&place.member("name"), &stage.name)?;
    place.member("effect").ensure(
        effect_matches_phase(stage),
        "the effect does not match the phase; only `mutate` and `run` stages have an effect other than `read`",
    )?;
    let args = place.member("args");
    let mut names = HashSet::new();
    for (index, arg) in stage.args.iter().enumerate() {
        let arg_place = args.index(index);
        arg_place.object(arg.span.as_ref())?;
        let name = arg_place.member("name");
        identifier(&name, &arg.name)?;
        unique(
            &name,
            &mut names,
            &arg.name,
            "duplicate parameter; keep a single argument per parameter",
        )?;
        bound_expr(&arg_place.member("value"), &arg.value, false)?;
    }
    Ok(())
}

/// Checks a reference of the bound form.
fn bound_ref(place: &Place, reference: &BoundRef) -> Checked {
    reference_names(place, &reference.name, &reference.fields)
}

/// Checks an expression of the bound tree at `place` and returns the first node that the tree of its layer does not allow.
fn bound_expr(place: &Place, expr: &BoundExpr, list_item: bool) -> Checked {
    place.object(None)?;
    match expr {
        BoundExpr::Null
        | BoundExpr::Bool { .. }
        | BoundExpr::Text { .. }
        | BoundExpr::Bytes { .. }
        | BoundExpr::Enum { .. } => Ok(()),
        BoundExpr::Glob { v } => non_empty(&place.member("v"), v, EMPTY_GLOB_MESSAGE),
        BoundExpr::Key { v } => non_empty(&place.member("v"), v, EMPTY_KEY_MESSAGE),
        BoundExpr::Int { v } => integer(&place.member("v"), *v, -MAX_SAFE_INTEGER),
        BoundExpr::Num { v } => finite(&place.member("v"), *v),
        BoundExpr::Size { v } | BoundExpr::Dur { v } => unsigned(&place.member("v"), *v),
        BoundExpr::Regex { v, flags } => {
            non_empty(&place.member("v"), v, EMPTY_PATTERN_MESSAGE)?;
            regex_flags(&place.member("flags"), flags)
        }
        BoundExpr::Range { lo, hi } => range(place, *lo, *hi, -MAX_SAFE_INTEGER),
        BoundExpr::Path { v } => place.member("v").ensure(
            is_canonical_path(v),
            "a path must be absolute and canonical: `/` separators, no empty, `.` or `..` segments",
        ),
        BoundExpr::Instant { v } => place.member("v").ensure(
            is_canonical_instant(v),
            "an instant must be an RFC 3339 time in UTC with the suffix `Z` and no trailing zero in the fraction, for example `2026-01-31T12:00:00Z`",
        ),
        BoundExpr::Ref(reference) => bound_ref(place, reference),
        _ => bound_composite(place, expr, list_item),
    }
}

/// Checks a composite expression of the bound form.
fn bound_composite(place: &Place, expr: &BoundExpr, list_item: bool) -> Checked {
    match expr {
        BoundExpr::List { items } => {
            let items_place = place.member("items");
            items
                .iter()
                .enumerate()
                .try_for_each(|(index, item)| bound_expr(&items_place.index(index), item, true))
        }
        BoundExpr::Map { entries } => {
            let entries_place = place.member("entries");
            let mut keys = HashSet::new();
            for (index, entry) in entries.iter().enumerate() {
                let entry_place = entries_place.index(index);
                entry_place.object(None)?;
                unique(
                    &entry_place.member("k"),
                    &mut keys,
                    &entry.k,
                    MAP_KEY_MESSAGE,
                )?;
                bound_expr(&entry_place.member("v"), &entry.v, false)?;
            }
            Ok(())
        }
        BoundExpr::Spread { x } => {
            place.ensure(list_item, SPREAD_MESSAGE)?;
            bound_expr(&place.member("x"), x, false)
        }
        BoundExpr::Sub { p } => bound_pipeline(&place.member("p"), p).map(drop),
        _ => bound_operation(place, expr),
    }
}

/// Checks an operation of the bound form.
fn bound_operation(place: &Place, expr: &BoundExpr) -> Checked {
    match expr {
        BoundExpr::Field { name, of } => {
            identifier(&place.member("name"), name)?;
            of.as_deref()
                .map_or(Ok(()), |of| bound_expr(&place.member("of"), of, false))
        }
        BoundExpr::Call { function, args } => {
            identifier(&place.member("fn"), function)?;
            let args_place = place.member("args");
            args.iter()
                .enumerate()
                .try_for_each(|(index, arg)| bound_expr(&args_place.index(index), arg, false))
        }
        BoundExpr::Un { x, .. } => bound_expr(&place.member("x"), x, false),
        BoundExpr::Bin { l, r, .. } => {
            bound_expr(&place.member("l"), l, false)?;
            bound_expr(&place.member("r"), r, false)
        }
        _ => Err(place.fail("unsupported node kind")),
    }
}

const MAP_KEY_MESSAGE: &str = "duplicate map key; keep a single entry per key";

const SPREAD_MESSAGE: &str = "a spread is admissible only as a list element";

const EMPTY_PATTERN_MESSAGE: &str = "a regular expression pattern must not be empty";

const EMPTY_GLOB_MESSAGE: &str = "a glob must not be empty";

const EMPTY_KEY_MESSAGE: &str = "a key must not be empty";

/// Checks that the text is not empty.
fn non_empty(place: &Place, text: &str, message: &str) -> Checked {
    place.ensure(!text.is_empty(), message)
}

/// Checks the names of the reference and its fields.
fn reference_names(place: &Place, reference: &str, fields: &[String]) -> Checked {
    name(&place.member("name"), reference)?;
    let fields_place = place.member("fields");
    for (index, field) in fields.iter().enumerate() {
        identifier(&fields_place.index(index), field)?;
    }
    Ok(())
}

/// Checks the version text.
fn version(place: &Place, text: &str) -> Checked {
    let supported = text.strip_prefix(MAJOR_PREFIX).is_some_and(|minor| {
        minor == "0"
            || (!minor.starts_with('0')
                && !minor.is_empty()
                && minor.bytes().all(|byte| byte.is_ascii_digit()))
    });
    place.ensure(
        supported,
        "the version must have the form `1.MINOR`, for example `1.0`",
    )
}

/// Checks the free-form values of the metadata.
fn free_form(place: &Place, meta: &Meta) -> Checked {
    let mut pending: Vec<(&Value, usize)> = meta
        .values()
        .map(|value| (value, place.level + 1))
        .collect();
    while let Some((value, level)) = pending.pop() {
        place.ensure(level <= MAX_DEPTH, DEPTH_MESSAGE)?;
        match value {
            Value::Object(members) => {
                pending.extend(members.values().map(|member| (member, level + 1)));
            }
            Value::Array(items) => pending.extend(items.iter().map(|item| (item, level + 1))),
            Value::Number(number) => place.ensure(is_safe_number(number), META_INTEGER_MESSAGE)?,
            _ => {}
        }
    }
    Ok(())
}

const META_INTEGER_MESSAGE: &str =
    "an integer of the metadata must lie within -(2^53 - 1)..=2^53 - 1";

/// Returns `true` for a floating-point number and for an integer within
/// ±(2^53 - 1), which deterministic CBOR and canonical JSON represent exactly.
fn is_safe_number(number: &serde_json::Number) -> bool {
    if number.is_i64() || number.is_u64() {
        number
            .as_i64()
            .is_some_and(|value| (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&value))
    } else {
        true
    }
}

/// Returns `true` for an identifier: `[a-z][a-z0-9_]*`, at most
/// [`MAX_IDENTIFIER_LEN`] bytes.
#[must_use]
pub fn is_identifier(text: &str) -> bool {
    let mut bytes = text.bytes();
    text.len() <= MAX_IDENTIFIER_LEN
        && bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// Returns `true` for a word reserved by the language, which cannot name a
/// binding, a reference or an identifier value.
#[must_use]
pub fn is_reserved_word(text: &str) -> bool {
    KEYWORDS.contains(&text)
}

/// Checks that the text is an identifier.
fn identifier(place: &Place, text: &str) -> Checked {
    place.ensure(
        is_identifier(text),
        "an identifier must match `[a-z][a-z0-9_]*` and have at most 64 characters",
    )
}

/// Checks that the text is a valid name.
fn name(place: &Place, text: &str) -> Checked {
    identifier(place, text)?;
    place.ensure(
        !is_reserved_word(text),
        "a reserved word cannot be used as a name; choose another name",
    )
}

/// Checks a command name of the surface form.
fn surface_command_name(place: &Place, name: &str) -> Checked {
    place.ensure(
        name.len() <= MAX_COMMAND_NAME_LEN && name.split('.').all(is_identifier),
        "a command name must be identifiers joined by `.`, at most 129 characters",
    )
}

/// Checks a command name of the bound form.
fn bound_command_name(place: &Place, name: &str) -> Checked {
    place.ensure(
        name.len() <= MAX_COMMAND_NAME_LEN
            && name.split('.').count() <= MAX_BOUND_NAME_SEGMENTS
            && name.split('.').all(is_identifier),
        "a bound command name must be an identifier or a group and an identifier joined by `.`",
    )
}

/// Checks the flags of a regular expression.
fn regex_flags(place: &Place, flags: &str) -> Checked {
    let mut remaining = REGEX_FLAGS;
    let canonical = flags.chars().all(|flag| match remaining.find(flag) {
        Some(position) => {
            remaining = &remaining[position + flag.len_utf8()..];
            true
        }
        None => false,
    });
    place.ensure(
        canonical,
        "regular expression flags must be drawn from `imsx`, each at most once, in this order",
    )
}

/// Checks that the integer is not below the minimum.
fn integer(place: &Place, value: i64, min: i64) -> Checked {
    place.ensure(
        (min..=MAX_SAFE_INTEGER).contains(&value),
        if min == 0 {
            "the integer must lie within 0..=2^53 - 1; write a negative number as `neg` applied to `int`"
        } else {
            "the integer must lie within -(2^53 - 1)..=2^53 - 1"
        },
    )
}

/// Checks that the unsigned value fits in a signed integer.
fn unsigned(place: &Place, value: u64) -> Checked {
    place.ensure(
        i64::try_from(value).is_ok_and(|value| value <= MAX_SAFE_INTEGER),
        "the integer must not exceed 2^53 - 1",
    )
}

/// Checks that the number is finite.
fn finite(place: &Place, value: f64) -> Checked {
    place.ensure(
        value.is_finite(),
        "the number must be finite; NaN and infinities are not admissible",
    )
}

/// A number of a surface tree: finite and not below zero, since a negative
/// number is written as a negation (`un` with `op: "neg"`).
fn non_negative(place: &Place, value: f64) -> Checked {
    finite(place, value)?;
    place.ensure(
        value >= 0.0,
        "the number must not be negative; write a negative number as a negation",
    )
}

/// Checks the bounds of a range.
fn range(place: &Place, lo: Option<i64>, hi: Option<i64>, min: i64) -> Checked {
    if let Some(lo) = lo {
        integer(&place.member("lo"), lo, min)?;
    }
    if let Some(hi) = hi {
        integer(&place.member("hi"), hi, min)?;
    }
    Ok(())
}

/// Checks that the key was not seen before.
fn unique<'a>(place: &Place, seen: &mut HashSet<&'a str>, key: &'a str, message: &str) -> Checked {
    place.ensure(seen.insert(key), message)
}

/// Returns `true` for an absolute path in the canonical form of a bound tree.
///
/// Admissible forms are `/a/b` (POSIX), `C:/a/b` (drive letter in upper case),
/// `//server/share/a` (UNC) and `scheme:/a/b` (a lower-case provider name of
/// at least two letters). Backslashes, NUL, empty segments, `.` and `..`
/// segments and a trailing `/` other than the root are not admissible.
///
/// # Examples
///
/// ```
/// use nurt_syntax::validate::is_canonical_path;
///
/// assert!(is_canonical_path("/srv/app"));
/// assert!(is_canonical_path("C:/Users"));
/// assert!(!is_canonical_path("src/app"));
/// assert!(!is_canonical_path("/srv/../etc"));
/// ```
/// The example shows the use of `is_canonical_path`.
#[must_use]
pub fn is_canonical_path(path: &str) -> bool {
    if path.contains(['\\', '\0']) {
        return false;
    }
    let rest = if let Some(unc) = path.strip_prefix("//") {
        let mut parts = unc.splitn(3, '/');
        let server = parts.next().unwrap_or_default();
        let share = parts.next().unwrap_or_default();
        if server.is_empty() || share.is_empty() {
            return false;
        }
        match parts.next() {
            Some(tail) => format!("/{tail}"),
            None => String::new(),
        }
    } else if path.starts_with('/') {
        path.to_owned()
    } else if let Some((prefix, tail)) = path.split_once(':') {
        let drive = prefix.len() == 1 && prefix.bytes().all(|byte| byte.is_ascii_uppercase());
        let provider = prefix.len() >= 2 && prefix.bytes().all(|byte| byte.is_ascii_lowercase());
        if !(drive || provider) || !tail.starts_with('/') {
            return false;
        }
        tail.to_owned()
    } else {
        return false;
    };
    if rest.is_empty() || rest == "/" {
        return true;
    }
    rest.split('/')
        .skip(1)
        .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// Layout of the date and time of an RFC 3339 instant; `d` stands for a digit.
const INSTANT_LAYOUT: &[u8] = b"dddd-dd-ddTdd:dd:dd";

/// Layout of a numeric UTC offset after its sign.
const OFFSET_LAYOUT: &[u8] = b"dd:dd";

/// Number of months in a year.
const MONTHS: u32 = 12;

/// Number of hours in a day.
const HOURS: u32 = 24;

/// Number of minutes in an hour.
const MINUTES: u32 = 60;

/// Largest second of a minute; RFC 3339 admits the leap second 60.
const MAX_SECOND: u32 = 60;

/// Reports whether the text follows the layout.
fn layout_matches(text: &str, layout: &[u8]) -> bool {
    text.len() == layout.len()
        && text
            .bytes()
            .zip(layout)
            .all(|(byte, &expected)| match expected {
                b'd' => byte.is_ascii_digit(),
                literal => byte == literal,
            })
}

/// Parses the number in the range of the text.
fn number(text: &str, range: std::ops::Range<usize>) -> u32 {
    text.get(range)
        .and_then(|digits| digits.parse().ok())
        .unwrap_or_default()
}

/// Returns the number of days in the month of the year.
fn days_in_month(year: u32, month: u32) -> u32 {
    const DAYS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    let index = usize::try_from(month.saturating_sub(1)).unwrap_or_default();
    match DAYS.get(index) {
        Some(28) if leap => 29,
        Some(days) => *days,
        None => 0,
    }
}

/// Returns `true` for an RFC 3339 date and time (`date-time` of section 5.6):
/// `YYYY-MM-DDTHH:MM:SS`, an optional fraction of at least one digit and the
/// offset `Z` or `±HH:MM`. The date must exist in the calendar.
///
/// # Examples
///
/// ```
/// use nurt_syntax::validate::is_rfc3339;
///
/// assert!(is_rfc3339("2026-02-28T23:59:59.5Z"));
/// assert!(is_rfc3339("2024-02-29T00:00:00+01:00"));
/// assert!(!is_rfc3339("2026-02-29T00:00:00Z"));
/// assert!(!is_rfc3339("2026-01-01 00:00:00Z"));
/// ```
/// The example shows the use of `is_rfc3339`.
#[must_use]
pub fn is_rfc3339(text: &str) -> bool {
    let Some((date_time, rest)) = text.split_at_checked(INSTANT_LAYOUT.len()) else {
        return false;
    };
    if !layout_matches(date_time, INSTANT_LAYOUT) {
        return false;
    }
    let (year, month, day) = (
        number(date_time, 0..4),
        number(date_time, 5..7),
        number(date_time, 8..10),
    );
    let (hour, minute, second) = (
        number(date_time, 11..13),
        number(date_time, 14..16),
        number(date_time, 17..19),
    );
    let valid_date =
        (1..=MONTHS).contains(&month) && (1..=days_in_month(year, month)).contains(&day);
    let valid_time = hour < HOURS && minute < MINUTES && second <= MAX_SECOND;
    let offset = match rest.strip_prefix('.') {
        Some(fraction) => {
            let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 {
                return false;
            }
            &fraction[digits..]
        }
        None => rest,
    };
    let valid_offset = offset == "Z"
        || offset.strip_prefix(['+', '-']).is_some_and(|numeric| {
            layout_matches(numeric, OFFSET_LAYOUT)
                && number(numeric, 0..2) < HOURS
                && number(numeric, 3..5) < MINUTES
        });
    valid_date && valid_time && valid_offset
}

/// Returns `true` for an instant in the canonical form of a bound tree: an
/// RFC 3339 time in UTC with the suffix `Z`, seconds from 00 to 59 and a
/// fraction of at most nine digits without a trailing zero.
#[must_use]
pub fn is_canonical_instant(text: &str) -> bool {
    let Some(body) = text.strip_suffix('Z') else {
        return false;
    };
    if !is_rfc3339(text) || body.as_bytes().get(17..19) == Some(b"60".as_slice()) {
        return false;
    }
    match body.split_once('.') {
        Some((_, fraction)) => fraction.len() <= 9 && !fraction.ends_with('0'),
        None => true,
    }
}

/// Checks that every member of a received document is kept by its typed form.
///
/// `received` is the JSON value of a document as decoded from its encoding;
/// `typed` is the JSON value produced by serializing the typed tree decoded
/// from it. A member present in `received` and absent from `typed` at the same
/// position is unknown to the format, unless it is a member that the typed
/// tree omits when it holds its default value: `"fields": []`,
/// `"waits": false` and `"default": false`.
///
/// # Errors
///
/// Returns `E_AST_SCHEMA` with the JSON Pointer of the first unknown member.
///
/// # Examples
///
/// ```
/// use nurt_contracts::ast::AstDocument;
/// use nurt_syntax::validate::check_members;
///
/// let text = r#"{"nurt":"1.0","program":{"statements":[{"t":"pipeline",
///     "head":{"t":"stage","name":"count","args":[]},"stages":[]}]}}"#;
/// let received: serde_json::Value = serde_json::from_str(text)?;
/// let document: AstDocument = serde_json::from_value(received.clone())?;
/// let typed = serde_json::to_value(&document)?;
/// assert!(check_members(&received, &typed).is_ok());
///
/// let mut extended = received.clone();
/// extended["program"]["statements"][0]["head"]["effect"] = "read".into();
/// assert!(check_members(&extended, &typed).is_err());
/// # Ok::<(), serde_json::Error>(())
/// ```
/// The example shows the use of `check_members`.
pub fn check_members(received: &Value, typed: &Value) -> Result<(), SyntaxError> {
    let mut pending = vec![(received, typed, String::new())];
    while let Some((received, typed, pointer)) = pending.pop() {
        match (received, typed) {
            (Value::Object(members), Value::Object(kept)) => {
                for (name, value) in members {
                    let member = format!("{pointer}/{}", escape_pointer_segment(name));
                    match kept.get(name) {
                        Some(kept_value) => pending.push((value, kept_value, member)),
                        None if is_normalized_default(name, value) => {}
                        None => {
                            return Err(violation(
                                &member,
                                format!("unknown member `{name}`; remove it"),
                            ));
                        }
                    }
                }
            }
            (Value::Array(items), Value::Array(kept)) => {
                for (index, (item, kept_item)) in items.iter().zip(kept).enumerate() {
                    pending.push((item, kept_item, format!("{pointer}/{index}")));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Reports whether the value is the normalized default of the member.
fn is_normalized_default(name: &str, value: &Value) -> bool {
    NORMALIZED_MEMBERS
        .iter()
        .any(|(member, default)| *member == name && default.matches(value))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
