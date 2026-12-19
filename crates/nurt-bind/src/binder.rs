// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bind::binder
// Responsibility:   Binding of programs, statements and pipelines.
// Dependencies:     nurt_contracts, nurt_correct, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Binding of programs, statements and pipelines.

use nurt_contracts::ast::{
    AST_VERSION, Arg, AstDocument, Expr, Head, Pipeline, Ref, Span, Stage, Statement,
};
use nurt_contracts::bound::{
    BoundDocument, BoundHead, BoundLet, BoundPipeline, BoundProgram, BoundRef, BoundStatement,
    SESSION_REFS,
};
use nurt_contracts::error::{Error, ErrorCode, Stage as ExecStage};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_contracts::spec::IoSpec;
use nurt_contracts::value::Bytes;
use nurt_correct::distance::{EXPECTED_LIMIT, NameEntry, NameIndex, NameKind, expected};
use nurt_syntax::print::try_print;

use crate::catalog::Catalog;
use crate::context::BindContext;
use crate::correct::{Applied, Corrector};
use crate::error::BindError;
use crate::fields::FieldTypes;
use crate::phase::Walk;

/// Kind of the records that flow into a stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Flow {
    /// The stage starts a pipeline and has no input.
    Start,
    /// The stage starts a sub-pipeline: it has no input when it accepts none,
    /// and otherwise receives records of any kind.
    Open,
    /// The stage receives records of one of the kinds, in order of preference.
    Records(Vec<IoSpec>),
}

impl Flow {
    /// Records whose kind is not known when the program is bound.
    pub(crate) fn any() -> Self {
        Self::Records(vec![IoSpec::Any])
    }
}

/// Role of a pipeline in the program.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Mode<'m> {
    /// A pipeline statement.
    Statement,
    /// The pipeline of `let name = …`.
    Let(&'m str),
    /// A sub-pipeline in a place of type `pipeline`.
    Sub,
}

/// Position of a top-level stage in the surface program, used to build ready
/// replacement programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Location {
    statement: usize,
    stage: Option<usize>,
}

/// State of one binding call.
pub(crate) struct Binder<'a> {
    pub(crate) catalog: &'a Catalog,
    pub(crate) context: &'a BindContext,
    document: &'a AstDocument,
    pub(crate) lets: Vec<(String, Flow)>,
    location: Option<Location>,
    /// Names read without `@` in the constructs in scope: loop variables.
    pub(crate) vars: Vec<String>,
    /// Functions defined so far.
    pub(crate) functions: Vec<crate::flow::Function>,
    /// Number of loops around the statement being bound.
    pub(crate) loops: usize,
    /// Number of blocks around the statement being bound.
    pub(crate) nesting: usize,
    /// Whether the body of a function is bound: no name of the caller is visible.
    pub(crate) isolated: bool,
    /// Flow of the last pipeline bound as a value in an expression.
    pub(crate) last_flow: Option<Flow>,
    /// Types of the fields of the records of the loop variables in scope.
    pub(crate) var_types: Vec<(String, FieldTypes)>,
    /// Whether a reading pipeline in parentheses is a value.
    pub(crate) allow_sub: bool,
    /// Correction of names and literals; absent for a binding without
    /// correction.
    pub(crate) corrector: Option<&'a Corrector<'a>>,
    /// Depth of the parts of the binding where corrections are suppressed.
    pub(crate) strict: usize,
    /// Corrections made so far.
    pub(crate) applied: Vec<Applied>,
    /// Fields of the records that flow into the stage being bound; absent
    /// when their kind is not known.
    pub(crate) fields: Option<Vec<&'static str>>,
    /// Types of those fields whose type is known.
    pub(crate) field_types: FieldTypes,
    /// Kind of the record that the next sub-pipeline receives, given by the
    /// catalog (`input` of a parameter of type `pipeline`); absent when the
    /// kind is not known.
    pub(crate) sub_input: Option<IoSpec>,
    /// Fields that the stages before the one being bound add to records of
    /// the same kind, such as `count` of `distinct`.
    pub(crate) added_fields: Vec<&'static str>,
}

/// Major version of the surface tree format accepted by the binder.
const AST_MAJOR: &str = "1";

/// Binds a surface tree.
pub(crate) fn bind_document(
    document: &AstDocument,
    catalog: &Catalog,
    context: &BindContext,
) -> Result<BoundDocument, BindError> {
    run(document, catalog, context, None).map(|(bound, _)| bound)
}

/// Binds a surface tree with correction of names and literals and returns
/// the corrections made.
pub(crate) fn bind_corrected(
    document: &AstDocument,
    catalog: &Catalog,
    context: &BindContext,
    corrector: &Corrector<'_>,
) -> Result<(BoundDocument, Vec<Applied>), BindError> {
    run(document, catalog, context, Some(corrector))
}

/// Binds the document against the catalog and the context.
fn run(
    document: &AstDocument,
    catalog: &Catalog,
    context: &BindContext,
    corrector: Option<&Corrector<'_>>,
) -> Result<(BoundDocument, Vec<Applied>), BindError> {
    check_version(&document.nurt)?;
    let mut binder = Binder::with_corrector(catalog, context, document, corrector);
    let statements = binder.statements()?;
    let bound = BoundDocument::new(
        catalog.revision(),
        context.corr_rev.clone(),
        BoundProgram { statements },
    );
    Ok((bound, binder.applied))
}

/// Checks that the version of the document is supported.
fn check_version(version: &str) -> Result<(), BindError> {
    let major = version.split_once('.').map_or(version, |(major, _)| major);
    if major == AST_MAJOR {
        return Ok(());
    }
    Err(BindError::from(
        Error::new(
            ErrorCode::AstVersion,
            format!(
                "tree version {version} is not supported; send a tree of version {AST_VERSION}"
            ),
        )
        .with_stage(ExecStage::Parse),
    ))
}

impl<'a> Binder<'a> {
    /// A binder without corrections over a document that holds no program,
    /// for binding single values.
    pub(crate) fn bare(
        catalog: &'a Catalog,
        context: &'a BindContext,
        document: &'a AstDocument,
    ) -> Self {
        Self::with_corrector(catalog, context, document, None)
    }

    /// Creates the binder with the corrector.
    fn with_corrector(
        catalog: &'a Catalog,
        context: &'a BindContext,
        document: &'a AstDocument,
        corrector: Option<&'a Corrector<'a>>,
    ) -> Self {
        Self {
            catalog,
            context,
            document,
            lets: Vec::new(),
            location: None,
            vars: Vec::new(),
            functions: Vec::new(),
            loops: 0,
            nesting: 0,
            isolated: false,
            last_flow: None,
            var_types: Vec::new(),
            allow_sub: false,
            corrector,
            strict: 0,
            applied: Vec::new(),
            fields: None,
            field_types: FieldTypes::new(),
            sub_input: None,
            added_fields: Vec::new(),
        }
    }

    /// Binds the statements of the document.
    fn statements(&mut self) -> Result<Vec<BoundStatement>, BindError> {
        let document = self.document;
        if document.program.statements.is_empty() {
            return Err(BindError::from(
                Error::new(
                    ErrorCode::AstSchema,
                    "the program has no statement; write at least one pipeline",
                )
                .with_stage(ExecStage::Parse),
            ));
        }
        if let Some(script) = self.script_steps(&document.program.statements) {
            return script;
        }
        let mut bound = Vec::with_capacity(document.program.statements.len());
        for (index, statement) in document.program.statements.iter().enumerate() {
            bound.push(self.statement(index, statement)?);
        }
        Ok(bound)
    }

    /// Binds the statement at the index.
    pub(crate) fn statement(
        &mut self,
        index: usize,
        statement: &Statement,
    ) -> Result<BoundStatement, BindError> {
        match statement {
            Statement::Let(binding) => {
                // In a block a `let` may hold a change: `steps` passes its result
                // to the later steps.
                let mode = if self.nesting > 0 {
                    Mode::Statement
                } else {
                    Mode::Let(&binding.name)
                };
                let (value, flow) = self.pipeline(&binding.value, mode, Some(index))?;
                self.lets.push((binding.name.clone(), flow));
                Ok(BoundStatement::Let(BoundLet {
                    name: binding.name.clone(),
                    value,
                    span: binding.span,
                }))
            }
            Statement::Pipeline(pipeline) => self
                .pipeline(pipeline, Mode::Statement, Some(index))
                .map(|(pipeline, _)| BoundStatement::Pipeline(pipeline)),
            other => self.construct(index, other),
        }
    }

    /// Binds a pipeline and returns it with the kind of its output records.
    pub(crate) fn pipeline(
        &mut self,
        pipeline: &Pipeline,
        mode: Mode<'_>,
        statement: Option<usize>,
    ) -> Result<(BoundPipeline, Flow), BindError> {
        let let_name = match mode {
            Mode::Let(name) => Some(name),
            Mode::Statement | Mode::Sub => None,
        };
        // The kind of the record of a sub-pipeline is for its own head only.
        let sub_input = if matches!(mode, Mode::Sub) {
            self.sub_input.take()
        } else {
            None
        };
        let rewritten;
        let pipeline = if self.vars.is_empty() {
            pipeline
        } else {
            let mut copy = pipeline.clone();
            crate::flow::rewrite_pipeline(&mut copy, &self.vars);
            rewritten = copy;
            &rewritten
        };
        let chained;
        let pipeline = match crate::pipe::merge_chain(pipeline) {
            Some(merged) => {
                chained = merged;
                &chained
            }
            None => pipeline,
        };
        let mut walk = Walk::new(pipeline, let_name);
        let mut stages = Vec::new();
        let mut added: Vec<&'static str> = Vec::new();
        let (head, mut flow) = match &pipeline.head {
            Head::Stage(stage)
                if self.catalog.command(&stage.name).is_none()
                    && self.functions.iter().any(|known| known.name == stage.name) =>
            {
                let call = match self.call(stage) {
                    Some(call) => call?,
                    None => return Err(internal("a known function was not found")),
                };
                (BoundHead::Call(call), Flow::any())
            }
            Head::Ref(reference) => {
                let (name, flow) = self.resolve_let(reference)?;
                (
                    BoundHead::Ref(BoundRef {
                        name,
                        fields: reference.fields.clone(),
                    }),
                    flow,
                )
            }
            Head::Stage(stage) => {
                self.location = statement.map(|statement| Location {
                    statement,
                    stage: None,
                });
                let start = match (mode, sub_input) {
                    // A head that reads records gets the record of the kind the
                    // catalog names, so the fields it reads are checked; a
                    // source keeps the open start.
                    (Mode::Sub, Some(kind)) if self.reads_records(stage) => {
                        Flow::Records(vec![kind])
                    }
                    (Mode::Sub, _) => Flow::Open,
                    _ => Flow::Start,
                };
                let mut bound = self.command(stage, &start)?.into_iter();
                let Some(mut first) = bound.next() else {
                    return Err(internal("binding a stage produced no stage"));
                };
                walk.place(&mut first, 0, true)?;
                let mut flow = first.output.clone();
                added = crate::fields::added_after(&first.stage.name, &start, &flow, &added);
                for mut next in bound {
                    walk.place(&mut next, 0, false)?;
                    added = crate::fields::added_after(&next.stage.name, &flow, &next.output, &added);
                    flow = next.output.clone();
                    stages.push(next.stage);
                }
                (BoundHead::Stage(first.stage), flow)
            }
            _ => return Err(unsupported("pipeline head")),
        };
        for (position, stage) in pipeline.stages.iter().enumerate() {
            let index = position + 1;
            let spec = self.spec(stage)?;
            walk.admit(spec, stage, index)?;
            self.location = statement.map(|statement| Location {
                statement,
                stage: Some(position),
            });
            let outer_added = std::mem::replace(&mut self.added_fields, added.clone());
            let bound_stages = self.command(stage, &flow);
            self.added_fields = outer_added;
            for mut bound in bound_stages? {
                walk.place(&mut bound, index, false)?;
                added = crate::fields::added_after(&bound.stage.name, &flow, &bound.output, &added);
                flow = bound.output.clone();
                stages.push(bound.stage);
            }
        }
        Ok((
            BoundPipeline {
                head,
                stages,
                span: pipeline.span,
            },
            flow,
        ))
    }

    /// Whether the stage of the catalog named by `stage` takes records as
    /// input.
    fn reads_records(&self, stage: &Stage) -> bool {
        self.catalog
            .command(&stage.name)
            .is_some_and(|spec| spec.input.iter().any(|input| !input.is_none()))
    }

    /// Binds a sub-pipeline that receives one record of the kind `input`, as
    /// the catalog names it for a parameter of type `pipeline`; without a
    /// kind the records are not known.
    pub(crate) fn sub_pipeline_of(
        &mut self,
        pipeline: &Pipeline,
        input: Option<&str>,
    ) -> Result<BoundPipeline, BindError> {
        self.sub_input = input.map(|kind| IoSpec::Record(kind.to_owned()));
        let bound = self.sub_pipeline(pipeline);
        self.sub_input = None;
        bound
    }

    /// Binds a sub-pipeline in a place of type `pipeline`.
    pub(crate) fn sub_pipeline(&mut self, pipeline: &Pipeline) -> Result<BoundPipeline, BindError> {
        let location = self.location.take();
        let fields = self.fields.take();
        let field_types = std::mem::take(&mut self.field_types);
        let added_fields = std::mem::take(&mut self.added_fields);
        let bound = self.pipeline(pipeline, Mode::Sub, None);
        self.location = location;
        self.fields = fields;
        self.field_types = field_types;
        self.added_fields = added_fields;
        bound.map(|(pipeline, flow)| {
            self.last_flow = Some(flow);
            pipeline
        })
    }

    /// Binds a reference to a named result.
    pub(crate) fn reference(&mut self, reference: &Ref) -> Result<BoundRef, BindError> {
        self.resolve_let(reference).map(|(name, _)| BoundRef {
            name,
            fields: reference.fields.clone(),
        })
    }

    /// Returns the kind of the records of a named result; the facts of the
    /// session (`@last`, `@changed`, `@failed`) are known without a `let`.
    pub(crate) fn let_flow(&self, name: &str) -> Option<Flow> {
        self.lets
            .iter()
            .rev()
            .find(|(known, _)| known == name)
            .map(|(_, flow)| flow.clone())
            .or_else(|| {
                (!self.isolated
                    && (self.context.lets.iter().any(|known| known == name)
                        || SESSION_REFS.contains(&name)))
                .then(Flow::any)
            })
    }

    /// Returns the names of the results known at this point.
    pub(crate) fn let_names(&self) -> Vec<String> {
        self.lets
            .iter()
            .map(|(name, _)| name.clone())
            .chain(self.context.lets.iter().cloned())
            .collect()
    }

    /// Error for a reference to a name that is not known.
    pub(crate) fn unknown_name(&self, reference: &Ref) -> BindError {
        let index = NameIndex::new(
            self.let_names()
                .into_iter()
                .map(|name| NameEntry::name(name, NameKind::Let)),
        );
        BindError::new(
            ErrorCode::UnknownName,
            format!(
                "unknown name `@{}`; define it first with `let {} = …`",
                reference.name, reference.name
            ),
        )
        .at(reference.span)
        .found(format!("@{}", reference.name))
        .expected(&expected(
            &reference.name,
            &index,
            NameKind::Let,
            EXPECTED_LIMIT,
        ))
        .help("let")
    }

    /// Returns the program with a named argument added to the stage being
    /// bound, printed in variant A; `None` inside a sub-pipeline.
    pub(crate) fn program_with(&self, param: &str, value: &str) -> Option<String> {
        self.program_edited(|stage| {
            stage.args.push(Arg {
                name: Some(param.to_owned()),
                value: Expr::Ident {
                    v: value.to_owned(),
                    span: None,
                },
                span: None,
            });
            true
        })
    }

    /// Returns the program with the positional argument written at `span` in
    /// the stage being bound turned into the named argument `name`, printed in
    /// variant A; `None` inside a sub-pipeline or when no positional argument
    /// has that span.
    pub(crate) fn program_naming(&self, span: Option<Span>, name: &str) -> Option<String> {
        let span = span?;
        self.program_edited(|stage| {
            let Some(index) = stage
                .args
                .iter()
                .position(|arg| arg.name.is_none() && arg.span == Some(span))
            else {
                return false;
            };
            let mut arg = stage.args.remove(index);
            arg.name = Some(name.to_owned());
            stage.args.push(arg);
            true
        })
    }

    /// Returns the program without the named argument `param` of the stage
    /// being bound, printed in variant A; `None` inside a sub-pipeline or when
    /// the stage has no such argument.
    pub(crate) fn program_without(&self, param: &str) -> Option<String> {
        self.program_edited(|stage| {
            let before = stage.args.len();
            stage.args.retain(|arg| arg.name.as_deref() != Some(param));
            stage.args.len() != before
        })
    }

    /// Returns the program without the argument written at `span` in the
    /// stage being bound, printed in variant A; `None` inside a
    /// sub-pipeline or when no argument has that span.
    pub(crate) fn program_without_arg(&self, span: Option<Span>) -> Option<String> {
        let span = span?;
        self.program_edited(|stage| {
            let before = stage.args.len();
            stage.args.retain(|arg| arg.span != Some(span));
            stage.args.len() != before
        })
    }

    /// Returns the program with the bare word, the integer or the boolean
    /// written at `span` in the stage being bound replaced by a text with the
    /// same characters, printed in variant A; `None` inside a sub-pipeline or
    /// when no such argument has that span.
    pub(crate) fn program_quoting(&self, span: Option<Span>) -> Option<String> {
        let span = span?;
        self.program_edited(|stage| {
            stage.args.iter_mut().any(|arg| {
                let (text, written) = match &arg.value {
                    Expr::Ident { v, span } => (v.clone(), *span),
                    Expr::Int { v, span } => (v.to_string(), *span),
                    Expr::Bool { v, span } => (v.to_string(), *span),
                    _ => return false,
                };
                if written != Some(span) {
                    return false;
                }
                arg.value = Expr::Text {
                    v: text,
                    span: None,
                };
                true
            })
        })
    }

    /// Returns the program with the text written at `span` in the stage being
    /// bound, at the top of an argument or inside a list or a map, replaced
    /// by the bare word `value`, printed in variant A; `None` inside a
    /// sub-pipeline or when no text has that span.
    pub(crate) fn program_unquoting(&self, span: Option<Span>, value: &str) -> Option<String> {
        let span = span?;
        self.program_edited(|stage| {
            stage
                .args
                .iter_mut()
                .any(|arg| unquote(&mut arg.value, span, value))
        })
    }

    /// Returns the program with every text of `written` (its span and value)
    /// replaced by the bare word of its value, printed in variant A; `None`
    /// when one of the texts is not found.
    pub(crate) fn program_unquoting_all(&self, written: &[(Span, String)]) -> Option<String> {
        self.program_edited(|stage| {
            written.iter().all(|(span, value)| {
                stage
                    .args
                    .iter_mut()
                    .any(|arg| unquote(&mut arg.value, *span, value))
            })
        })
    }

    /// Returns the program with the text written at `span` at the top of an
    /// argument of the stage being bound replaced by the bytes literal of the
    /// same characters (`"ab"` as `b"ab"`), printed in variant A; `None`
    /// inside a sub-pipeline or when no argument has a text with that span.
    pub(crate) fn program_bytes_of(&self, span: Option<Span>, text: &str) -> Option<String> {
        let span = span?;
        let replacement = Expr::Bytes {
            v: Bytes::new(text.as_bytes().to_vec()),
            span: None,
        };
        self.program_edited(|stage| {
            stage.args.iter_mut().any(|arg| match &arg.value {
                Expr::Text { span: written, .. } if *written == Some(span) => {
                    arg.value = replacement.clone();
                    true
                }
                _ => false,
            })
        })
    }

    /// Returns the program with the integer written at `span` in the stage
    /// being bound, at the top of an argument or inside a list or a map,
    /// replaced by `replacement`, printed in variant A; `None` inside a
    /// sub-pipeline or when no integer has that span.
    pub(crate) fn program_replacing(
        &self,
        span: Option<Span>,
        replacement: &Expr,
    ) -> Option<String> {
        let span = span?;
        self.program_edited(|stage| {
            stage
                .args
                .iter_mut()
                .any(|arg| replace_integer(&mut arg.value, span, replacement))
        })
    }

    /// Prints the program with the argument whose value is the operation at
    /// `span` replaced by its left operand `left`: the program without the
    /// flag of another shell written after the value (`"/a" -rf`).
    pub(crate) fn program_keeping_left(&self, span: Option<Span>, left: &Expr) -> Option<String> {
        let span = span?;
        self.program_edited(|stage| {
            stage.args.iter_mut().any(|arg| {
                let found = matches!(&arg.value, Expr::Bin { span: Some(at), .. } if *at == span);
                if found {
                    arg.value = left.clone();
                }
                found
            })
        })
    }

    /// Prints the program without the argument whose value has `span`: the
    /// program without a flag of another shell written as an argument.
    pub(crate) fn program_without_argument(&self, span: Option<Span>) -> Option<String> {
        let span = span?;
        self.program_edited(|stage| {
            let before = stage.args.len();
            stage
                .args
                .retain(|arg| crate::cast::expr_span(&arg.value) != Some(span));
            stage.args.len() != before
        })
    }

    /// Prints the program after `edit` changed the stage being bound; `edit`
    /// returns `false` when it changed nothing.
    fn program_edited(&self, edit: impl FnOnce(&mut Stage) -> bool) -> Option<String> {
        let location = self.location?;
        let mut document = self.document.clone();
        document.meta = None;
        let statement = document.program.statements.get_mut(location.statement)?;
        let pipeline = match statement {
            Statement::Let(binding) => &mut binding.value,
            Statement::Pipeline(pipeline) => pipeline,
            _ => return None,
        };
        let stage = match location.stage {
            None => match &mut pipeline.head {
                Head::Stage(stage) => stage,
                _ => return None,
            },
            Some(position) => pipeline.stages.get_mut(position)?,
        };
        if !edit(stage) {
            return None;
        }
        try_print(&document, SyntaxVariant::A)
            .ok()
            .map(|text| text.trim_end().to_owned())
    }
}

/// Replaces the text written at `span` in `expr` by the bare word `value`;
/// `false` when `expr` holds no text with that span.
fn unquote(expr: &mut Expr, span: Span, value: &str) -> bool {
    match expr {
        Expr::Text { span: written, .. } if *written == Some(span) => {
            *expr = Expr::Ident {
                v: value.to_owned(),
                span: None,
            };
            true
        }
        Expr::List { items, .. } => items.iter_mut().any(|item| unquote(item, span, value)),
        Expr::Map { entries, .. } => entries
            .iter_mut()
            .any(|entry| unquote(&mut entry.v, span, value)),
        _ => false,
    }
}

/// Replaces the integer written at `span` in `expr` by `replacement`;
/// `false` when `expr` holds no integer with that span.
fn replace_integer(expr: &mut Expr, span: Span, replacement: &Expr) -> bool {
    match expr {
        Expr::Int { span: written, .. } if *written == Some(span) => {
            *expr = replacement.clone();
            true
        }
        Expr::List { items, .. } => items
            .iter_mut()
            .any(|item| replace_integer(item, span, replacement)),
        Expr::Map { entries, .. } => entries
            .iter_mut()
            .any(|entry| replace_integer(&mut entry.v, span, replacement)),
        _ => false,
    }
}

/// Error for a node kind this version of the binder does not know.
pub(crate) fn unsupported(what: &str) -> BindError {
    BindError::from(
        Error::new(
            ErrorCode::AstVersion,
            format!("unsupported {what} kind; send a tree of version {AST_VERSION}"),
        )
        .with_stage(ExecStage::Parse),
    )
}

/// Error for a broken invariant of the binder or the catalog.
pub(crate) fn internal(message: impl Into<String>) -> BindError {
    BindError::new(ErrorCode::Internal, message)
}

/// Prints a pipeline as a program of one statement in variant A.
pub(crate) fn print_pipeline(pipeline: Pipeline) -> Option<String> {
    let document = AstDocument::new(nurt_contracts::ast::Program {
        statements: vec![Statement::Pipeline(pipeline)],
    });
    try_print(&document, SyntaxVariant::A)
        .ok()
        .map(|text| text.trim_end().to_owned())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
