// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bind::cast
// Responsibility:   Casting of surface expressions to the type of their place.
// Dependencies:     nurt_contracts, nurt_correct, nurt_types
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Casting of surface expressions to the type of their place.
//!
//! A quoted text becomes a `path`, `glob`, `instant`, `key`, `size` or
//! `duration` in a place of that type; a bare identifier becomes an `enum`
//! value or a record `field`; an integer becomes the range `n..n` in a place
//! of type `range`; a single value becomes a one-element list in a place of
//! a list type; constant negation is folded. Expressions evaluated on
//! records keep their structure and their identifiers become fields of the
//! input records. With correction, a literal that does not have the form of
//! its place is corrected by the type rules before it is reported.

use nurt_contracts::ast::{BinOp, Expr, KeySeg, MapEntry, Pipeline, Span, UnOp, joined_by_hyphen};
use nurt_contracts::bound::{BoundExpr, BoundMapEntry};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::keypath::KeyPath;
use nurt_contracts::spec::{Os, ParamType, ScalarType};
use nurt_correct::lexical::paths::LiteralFix;
use nurt_types::{Operand, ValueType, function_error, operation_error};

use crate::binder::{Binder, unsupported};
use crate::correct::{Applied, Change, PathReading, quoted};
use crate::error::BindError;
use crate::literal::{duration_ms, instant, is_percent, size_bytes};
use crate::path::{PathHost, PathProblem, resolve};

/// The range written as the word `all`: every line, page or record.
const ALL_RANGE: &str = "all";

/// Milliseconds in a second: an integer written for a duration is seconds.
const MILLIS_PER_SECOND: u64 = 1000;

/// Parameter place of a value, for error messages.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place<'p> {
    pub(crate) command: &'p str,
    pub(crate) param: &'p str,
    pub(crate) per_record: bool,
}

/// Failure of a cast: the kind of the expression does not fit the type, or
/// it fits and the value is not valid.
enum Cast {
    Mismatch,
    Failed(BindError),
}

type CastResult = Result<BoundExpr, Cast>;

impl From<BindError> for Cast {
    /// Converts the binding error into a failed result.
    fn from(error: BindError) -> Self {
        Self::Failed(error)
    }
}

impl Binder<'_> {
    /// Casts a written value to the type of its parameter.
    pub(crate) fn value(
        &mut self,
        expr: &Expr,
        ty: &ParamType,
        place: Place<'_>,
    ) -> Result<BoundExpr, BindError> {
        self.cast(expr, ty, place).map_err(|failure| match failure {
            Cast::Failed(error) => error,
            Cast::Mismatch => self.mismatch(expr, ty, place),
        })
    }

    /// Type error of a value; a bare word, an integer or a boolean in a place
    /// of type `text` comes with the program that writes it as a text, and a
    /// text in a place of type `bytes` with the program that writes it as a
    /// bytes literal.
    fn mismatch(&self, expr: &Expr, ty: &ParamType, place: Place<'_>) -> BindError {
        if let Some(flagged) = self.flag_mismatch(expr, ty, place) {
            return flagged;
        }
        let error = type_error(expr, ty, place);
        match self.mismatch_fix(expr, ty) {
            Some(program) => error.fix(program),
            None => error,
        }
    }

    /// The program that writes a value of the wrong type in the form its
    /// place takes: a bare word, an integer or a boolean as a text, a text
    /// that names a value of an enumeration as the bare word, a text as a
    /// bytes literal, an integer as a size or a duration; `None` otherwise.
    fn mismatch_fix(&self, expr: &Expr, ty: &ParamType) -> Option<String> {
        match expr {
            Expr::Ident { span, .. } | Expr::Int { span, .. } | Expr::Bool { span, .. }
                if takes_text(ty) =>
            {
                self.program_quoting(*span)
            }
            Expr::Text { v, span } => match ty {
                ParamType::Enum(values) if values.contains(v) => self.program_unquoting(*span, v),
                ParamType::Scalar(ScalarType::Bytes) => self.program_bytes_of(*span, v),
                _ => None,
            },
            Expr::Int { v, span } => {
                let replacement = self.unit_literal(*v, ty)?;
                self.program_replacing(*span, &replacement)
            }
            _ => None,
        }
    }

    /// The field that a subtraction written with no space around its hyphen
    /// names, read as a field list reads it: `headers.content-type` is the key
    /// `content-type` of `headers`, and `content-type` is the field of that
    /// name when the input records have it. `None` keeps the subtraction:
    /// `end - start`, `end-start` of records without the field `end-start`,
    /// and a subtraction of other values.
    fn key_with_hyphen(&self, expr: &Expr) -> Option<Expr> {
        match hyphenated_field(expr)? {
            key @ Expr::Field { of: Some(_), .. } => Some(key),
            Expr::Ident { v, span }
                if self
                    .fields
                    .as_ref()
                    .is_some_and(|fields| fields.contains(&v.as_str())) =>
            {
                Some(Expr::Ident { v, span })
            }
            _ => None,
        }
    }

    /// The refusal of a flag of another shell written for a place that takes
    /// no number: `-flag` after a value, read as a subtraction, or alone, as
    /// in `remove "/a" -rf`, read as a negated word; `None` for another value.
    fn flag_mismatch(&self, expr: &Expr, ty: &ParamType, place: Place<'_>) -> Option<BindError> {
        if takes_number(ty) {
            return None;
        }
        match expr {
            Expr::Bin {
                op: BinOp::Sub,
                l,
                r,
                span,
            } => {
                let Expr::Ident { v: flag, .. } = r.as_ref() else {
                    return None;
                };
                // A hyphen joined to a word (`headers.content-type`) is part of
                // a name; the program without `-type` would cut the name.
                let program = match hyphenated_field(expr) {
                    Some(_) => None,
                    None => self.program_keeping_left(*span, l),
                };
                Some(foreign_flag(flag, *span, place, program))
            }
            Expr::Un {
                op: UnOp::Neg,
                x,
                span,
            } => {
                let Expr::Ident { v: flag, .. } = x.as_ref() else {
                    return None;
                };
                Some(foreign_flag(
                    flag,
                    *span,
                    place,
                    self.program_without_argument(*span),
                ))
            }
            _ => None,
        }
    }

    /// The size or the duration that an integer written for a place of type
    /// `size` or `duration` stands for: bytes for a size, seconds for a
    /// duration. `None` for a negative integer, an overflow or another type.
    fn unit_literal(&self, value: i64, ty: &ParamType) -> Option<Expr> {
        let amount = u64::try_from(value).ok()?;
        let unit = ty
            .alternatives()
            .iter()
            .find_map(|alternative| match alternative {
                ParamType::Scalar(unit @ (ScalarType::Size | ScalarType::Duration)) => Some(*unit),
                _ => None,
            })?;
        match unit {
            ScalarType::Size => Some(Expr::Size {
                v: amount,
                span: None,
            }),
            _ => Some(Expr::Dur {
                v: amount.checked_mul(MILLIS_PER_SECOND)?,
                span: None,
            }),
        }
    }

    /// Casts an element of a list; a spread of a reference or of a list is
    /// kept as a spread.
    pub(crate) fn element(
        &mut self,
        expr: &Expr,
        ty: &ParamType,
        place: Place<'_>,
    ) -> Result<BoundExpr, BindError> {
        if let Expr::Spread { x, .. } = expr {
            let spread = match x.as_ref() {
                Expr::Ref(reference) => BoundExpr::Ref(self.reference(reference)?),
                Expr::List { .. } => {
                    let list = ParamType::List(Box::new(ty.clone()));
                    self.value(x, &list, place)?
                }
                other => return Err(type_error(other, ty, place)),
            };
            return Ok(BoundExpr::Spread {
                x: Box::new(spread),
            });
        }
        self.value(expr, ty, place)
    }

    /// Casts the expression to the type.
    fn cast(&mut self, expr: &Expr, ty: &ParamType, place: Place<'_>) -> CastResult {
        match expr {
            Expr::Ref(reference) => return Ok(BoundExpr::Ref(self.reference(reference)?)),
            Expr::Null { .. } => return Ok(BoundExpr::Null),
            // A text written for a list is the one element of the list, and
            // its escapes are read at the place of the element type: a text
            // for `list<path>` is read as a path, not as a text.
            Expr::Text { .. } if matches!(ty, ParamType::List(_)) => {}
            Expr::Text { span, .. } => match self.escape_reading(*span, ty) {
                Ok(Some(fix)) => return self.escaped(fix, *span, place, takes_text(ty)),
                Ok(None) => {}
                Err(error) => return Err(Cast::Failed(error)),
            },
            _ => {}
        }
        if let Some(error) = inserted_text_problem(expr, ty, place) {
            return Err(Cast::Failed(error));
        }
        if let Expr::Sub { p, span } = expr
            && takes_output(ty)
        {
            return Ok(self.output_pipeline(p, *span)?);
        }
        // `/tmp/.cache/a.txt` parses as a regular expression with fields and
        // divisions; a place that takes a path reads it as the path.
        let glued = takes_path(ty) && self.glued_path(expr).is_some();
        if !glued && place.per_record && is_record_expression(expr) {
            return Ok(self.expression(expr)?);
        }
        if !glued
            && (is_computed_from_names(expr)
                || self.calls_a_defined_function(expr)
                || (takes_text(ty) && matches!(expr, Expr::Bin { .. }) && is_text_join(expr)))
        {
            return Ok(self.expression(expr)?);
        }
        match ty {
            ParamType::Scalar(scalar) => self.scalar(expr, *scalar, place),
            ParamType::Enum(values) => match expr {
                Expr::Ident { v, span } => Ok(self.enum_value(v, *span, values, place)?),
                _ => Err(Cast::Mismatch),
            },
            ParamType::List(inner) => self.list(expr, inner, place),
            ParamType::Map(inner) => self.map(expr, inner, place),
            ParamType::Union(alternatives) => self.union(expr, alternatives, place),
            _ => Err(Cast::Mismatch),
        }
    }

    /// Takes the first alternative that fits as written; with correction,
    /// and only when no alternative fits as written, the first alternative
    /// that fits after a correction. When none fits, the first alternative
    /// whose kind fits but whose value is not valid reports its error.
    fn union(&mut self, expr: &Expr, alternatives: &[ParamType], place: Place<'_>) -> CastResult {
        let exact = self.exactly(|binder| binder.first_fit(expr, alternatives, place));
        let failure = match exact {
            Ok(value) => return Ok(value),
            Err(failure) => failure,
        };
        if self.active().is_none() {
            return Err(failure);
        }
        match (self.first_fit(expr, alternatives, place), failure) {
            (Ok(value), _) => Ok(value),
            (Err(Cast::Failed(error)), Cast::Mismatch) => Err(Cast::Failed(error)),
            (Err(_), failure) => Err(failure),
        }
    }

    /// Casts the expression to the first alternative that fits.
    fn first_fit(
        &mut self,
        expr: &Expr,
        alternatives: &[ParamType],
        place: Place<'_>,
    ) -> CastResult {
        let mut failure = None;
        for alternative in alternatives {
            let mark = self.applied.len();
            match self.cast(expr, alternative, place) {
                Ok(value) => return Ok(value),
                Err(Cast::Failed(error)) => {
                    self.applied.truncate(mark);
                    failure.get_or_insert(error);
                }
                Err(Cast::Mismatch) => self.applied.truncate(mark),
            }
        }
        failure.map_or(Err(Cast::Mismatch), |error| Err(Cast::Failed(error)))
    }

    /// The error of a bare word in a text place that is the name of a
    /// parameter, a `let` result or a loop variable of the program: the word
    /// is not read as text, because the value `@name` was most likely meant.
    fn bare_word_of_a_name(&self, expr: &Expr) -> Option<BindError> {
        let Expr::Ident { v, span } = expr else {
            return None;
        };
        if !self.lets.iter().any(|(name, _)| name == v) {
            return None;
        }
        Some(
            BindError::new(
                ErrorCode::Uncorrectable,
                format!(
                    "the bare word `{v}` is the name of `@{v}`; write `@{v}` for its value or `\"{v}\"` for the text"
                ),
            )
            .at(*span)
            .found(v.clone())
            .expected(&[format!("@{v}"), format!("\"{v}\"")]),
        )
    }

    /// Casts an expression to a scalar type of a parameter; the result is a
    /// typed value, or the mismatch or the failure of the cast, which the
    /// caller turns into the error of the place.
    fn scalar(&mut self, expr: &Expr, scalar: ScalarType, place: Place<'_>) -> CastResult {
        let cast = match plain_scalar(expr, scalar, place) {
            Some(cast) => cast,
            None => self.binder_scalar(expr, scalar, place),
        };
        match cast {
            Err(Cast::Mismatch) => match self.typed_literal(expr, scalar, place) {
                Some(corrected) => Ok(corrected?),
                None if scalar == ScalarType::Text => {
                    if let Some(error) = self.bare_word_of_a_name(expr) {
                        return Err(Cast::Failed(error));
                    }
                    self.bare_word_as_text(expr).ok_or(Cast::Mismatch)
                }
                None => Err(Cast::Mismatch),
            },
            other => other,
        }
    }

    /// Casts an expression to a scalar type whose cast needs the state of the
    /// binder: a value of any type, an expression, a pipeline, a field, a
    /// named expression, a path or an instant; a mismatch for another type.
    fn binder_scalar(&mut self, expr: &Expr, scalar: ScalarType, place: Place<'_>) -> CastResult {
        match scalar {
            ScalarType::Any => Ok(self.literal(expr)?),
            ScalarType::Expression => Ok(self.expression(expr)?),
            ScalarType::Pipeline => self.pipeline_value(expr, place),
            ScalarType::Field => self.field(expr, place),
            ScalarType::NamedExpression => self.named_expression(expr),
            ScalarType::Path => self.path(expr, place),
            ScalarType::Instant => self.instant(expr),
            _ => Err(Cast::Mismatch),
        }
    }

    /// Casts the expression to a list of the inner type.
    fn list(&mut self, expr: &Expr, inner: &ParamType, place: Place<'_>) -> CastResult {
        let Expr::List { items, .. } = expr else {
            // A map is not the single element of a list of any values:
            // `params: {low: 1}` of a parameter `list<any> | map<any>` binds
            // as the map, and the union reaches its map alternative.
            if matches!(expr, Expr::Map { .. })
                && matches!(inner, ParamType::Scalar(ScalarType::Any))
            {
                return Err(Cast::Mismatch);
            }
            return self
                .cast(expr, inner, place)
                .map(|value| BoundExpr::List { items: vec![value] });
        };
        let mut bound = Vec::with_capacity(items.len());
        for item in items {
            match self.element(item, inner, place) {
                Ok(value) => bound.push(value),
                Err(error) => {
                    return Err(self
                        .unquoted_list(item, items, inner, place)
                        .unwrap_or(error)
                        .into());
                }
            }
        }
        Ok(BoundExpr::List { items: bound })
    }

    /// Type error of a value of an enumeration written as a text in a list
    /// that has more such texts. The fix writes all of them as bare words at
    /// once, so that the program it gives binds.
    fn unquoted_list(
        &self,
        failed: &Expr,
        items: &[Expr],
        inner: &ParamType,
        place: Place<'_>,
    ) -> Option<BindError> {
        let ParamType::Enum(values) = inner else {
            return None;
        };
        let written: Vec<(Span, String)> = items
            .iter()
            .filter_map(|item| match item {
                Expr::Text {
                    v,
                    span: Some(span),
                } if values.contains(v) => Some((*span, v.clone())),
                _ => None,
            })
            .collect();
        let failed_is_text = written
            .iter()
            .any(|(span, _)| Some(*span) == expr_span(failed));
        if written.len() < 2 || !failed_is_text {
            return None;
        }
        let program = self.program_unquoting_all(&written)?;
        Some(type_error(failed, inner, place).fix(program))
    }

    /// Casts the expression to a map of the inner type.
    fn map(&mut self, expr: &Expr, inner: &ParamType, place: Place<'_>) -> CastResult {
        let Expr::Map { entries, .. } = expr else {
            return Err(Cast::Mismatch);
        };
        let mut bound: Vec<BoundMapEntry> = Vec::with_capacity(entries.len());
        for entry in entries {
            if bound.iter().any(|known| known.k == entry.k) {
                return Err(duplicate_key(entry).into());
            }
            let v = self.value(&entry.v, inner, place)?;
            bound.push(BoundMapEntry {
                k: entry.k.clone(),
                v,
            });
        }
        Ok(BoundExpr::Map { entries: bound })
    }

    /// Casts the expression to a path.
    fn path(&mut self, expr: &Expr, place: Place<'_>) -> CastResult {
        let (written, span, reading) = match expr {
            Expr::Text { v, span } => (v.clone(), *span, PathReading::Text),
            Expr::Regex { v, flags, span } => match self.regex_as_path(v, flags) {
                Some(written) => (written, *span, PathReading::Regex),
                None => return Err(Cast::Mismatch),
            },
            Expr::Bin { span, .. } | Expr::Field { span, .. } => match self.glued_path(expr) {
                Some(written) => (written, *span, PathReading::Glued),
                None => return Err(Cast::Mismatch),
            },
            _ => return Err(Cast::Mismatch),
        };
        self.path_text(&written, span, reading, place)
    }

    /// Resolves a path written as `written` and records its corrections.
    fn path_text(
        &mut self,
        written: &str,
        span: Option<Span>,
        reading: PathReading,
        place: Place<'_>,
    ) -> CastResult {
        let host = PathHost {
            os: self.context.host_os,
            base: self.context.base.as_deref(),
            home: self.context.home.as_deref(),
        };
        if names_paths_of_a_repository(place) {
            let without_base = PathHost { base: None, ..host };
            if resolve(written, without_base) == Err(PathProblem::Relative) {
                let v = if self.context.host_os == Os::Windows {
                    written.replace('\\', "/")
                } else {
                    written.to_owned()
                };
                return Ok(BoundExpr::Path { v });
            }
        }
        let path = resolve(written, host)
            .map_err(|problem| Cast::Failed(path_error(written, problem, span, place)))?;
        self.record_path(written, &path, span, reading);
        Ok(BoundExpr::Path { v: path })
    }

    /// Binds a text with escapes that its place reads as written (`L24`):
    /// a regular expression, or a Windows path whose backslashes separate.
    /// Its correction comes before the corrections of the path.
    ///
    /// The regular expression has the text as another reading only when the
    /// place takes a text (`text_allowed`). A place that takes only a regular
    /// expression has no other reading, so the correction offers no
    /// alternative that would fail with `E_TYPE` when it is sent.
    fn escaped(
        &mut self,
        fix: LiteralFix,
        span: Option<Span>,
        place: Place<'_>,
        text_allowed: bool,
    ) -> CastResult {
        match &fix.value {
            Expr::Regex { v, flags, .. } => {
                let mut applied = Applied::new(
                    fix.correction.clone(),
                    span,
                    Change::Expr(fix.value.clone()),
                );
                if text_allowed {
                    applied.correction.alternatives = vec![quoted(v)];
                    applied.alternatives = vec![Expr::Text {
                        v: v.clone(),
                        span: None,
                    }];
                }
                self.applied.push(applied);
                Ok(BoundExpr::Regex {
                    v: v.clone(),
                    flags: flags.clone(),
                })
            }
            Expr::Text { v, .. } => {
                let mark = self.applied.len();
                let bound = self.path_text(v, span, PathReading::Escapes, place)?;
                if let BoundExpr::Path { v: resolved } = &bound {
                    let mut applied = Applied::new(
                        fix.correction.clone(),
                        span,
                        Change::Expr(Expr::Text {
                            v: resolved.clone(),
                            span: None,
                        }),
                    );
                    applied.reading = Some(v.clone());
                    self.applied.insert(mark, applied);
                }
                Ok(bound)
            }
            _ => Err(Cast::Mismatch),
        }
    }

    /// Whether the expression is a call of a function that the program
    /// defines: its value is known only when the call runs.
    fn calls_a_defined_function(&self, expr: &Expr) -> bool {
        matches!(expr, Expr::Call { function, .. }
            if self.functions.iter().any(|known| &known.name == function))
    }

    /// Casts the expression to an instant.
    fn instant(&mut self, expr: &Expr) -> CastResult {
        match expr {
            Expr::Text { v, span } => match instant(v, &self.context.local_tz) {
                Some(value) => {
                    self.record_local_instant(v, &value, *span);
                    Ok(BoundExpr::Instant { v: value })
                }
                None => Err(Cast::Mismatch),
            },
            Expr::Call { .. } => Ok(self.expression(expr)?),
            _ => Err(Cast::Mismatch),
        }
    }

    /// Casts the expression to the value of a pipeline. A command of the
    /// catalog named without arguments, `session.changes` in
    /// `join (session.changes)`, is the pipeline of that command alone, also
    /// when the parser read its dotted name as a field. A pipeline written for
    /// a parameter whose catalog entry names the kind of its input record
    /// (`input`, as `handler` of `http.serve`) has the fields it reads checked
    /// against that kind.
    fn pipeline_value(&mut self, expr: &Expr, place: Place<'_>) -> CastResult {
        let input = self
            .catalog
            .command(place.command)
            .and_then(|spec| spec.param(place.param))
            .and_then(|param| param.input.clone());
        let pipeline = match expr {
            Expr::Sub { p, .. } => self.sub_pipeline_of(p, input.as_deref())?,
            _ => {
                let Some((name, span)) =
                    dotted_name(expr).filter(|(name, _)| self.catalog.command(name).is_some())
                else {
                    return Err(Cast::Mismatch);
                };
                let stage = nurt_contracts::ast::Stage {
                    name,
                    args: Vec::new(),
                    span,
                };
                self.sub_pipeline(&Pipeline {
                    head: nurt_contracts::ast::Head::Stage(stage),
                    stages: Vec::new(),
                    span,
                })?
            }
        };
        Ok(BoundExpr::Sub { p: pipeline })
    }

    /// Binds a field of the input records. The field `directory` of the
    /// grouping of `group` and `summarize` (`by: directory`) is the directory
    /// of the `path` of a record, so it is known when the records have a `path`.
    /// A name with a hyphen written with no space around it, as
    /// `headers.content-type`, is one field, not a subtraction.
    fn field(&mut self, expr: &Expr, place: Place<'_>) -> CastResult {
        match expr {
            Expr::Ident { v, .. }
                if self.groups_by_directory(v, place) || names_a_field_of_another_stream(place) =>
            {
                Ok(BoundExpr::Field {
                    name: v.clone(),
                    of: None,
                })
            }
            Expr::Ident { v, span } => Ok(BoundExpr::Field {
                name: self.field_name(v, *span)?,
                of: None,
            }),
            Expr::Field { .. } => Ok(self.expression(expr)?),
            Expr::Bin { op: BinOp::Sub, .. } => match hyphenated_field(expr) {
                Some(joined) => self.field(&joined, place),
                None => Err(Cast::Mismatch),
            },
            _ => Err(Cast::Mismatch),
        }
    }

    /// Casts a map expression that names its entries.
    fn named_expression(&mut self, expr: &Expr) -> CastResult {
        let Expr::Map { entries, .. } = expr else {
            return Err(Cast::Mismatch);
        };
        Ok(self.expression_map(entries)?)
    }

    /// Binds a value of type `any`: identifiers are enumeration values and
    /// lists and maps keep their elements as written.
    fn literal(&mut self, expr: &Expr) -> Result<BoundExpr, BindError> {
        match expr {
            Expr::Ident { v, .. } => Ok(BoundExpr::Enum { v: v.clone() }),
            Expr::List { items, .. } => {
                let mut bound = Vec::with_capacity(items.len());
                for item in items {
                    bound.push(match item {
                        Expr::Spread { x, .. } => BoundExpr::Spread {
                            x: Box::new(self.literal(x)?),
                        },
                        other => self.literal(other)?,
                    });
                }
                Ok(BoundExpr::List { items: bound })
            }
            Expr::Map { entries, .. } => {
                let mut bound: Vec<BoundMapEntry> = Vec::with_capacity(entries.len());
                for entry in entries {
                    if bound.iter().any(|known| known.k == entry.k) {
                        return Err(duplicate_key(entry));
                    }
                    bound.push(BoundMapEntry {
                        k: entry.k.clone(),
                        v: self.literal(&entry.v)?,
                    });
                }
                Ok(BoundExpr::Map { entries: bound })
            }
            Expr::Sub { p, .. } => Ok(BoundExpr::Sub {
                p: self.sub_pipeline(p)?,
            }),
            _ => self.expression(expr),
        }
    }

    /// Binds an expression evaluated on records: identifiers are fields of
    /// the current record and constant negation is folded.
    pub(crate) fn expression(&mut self, expr: &Expr) -> Result<BoundExpr, BindError> {
        if let Some(value) = constant(expr) {
            return Ok(value);
        }
        match expr {
            Expr::Ref(reference) => Ok(BoundExpr::Ref(self.reference(reference)?)),
            Expr::Ident { v, span } => Ok(BoundExpr::Field {
                name: self.field_name(v, *span)?,
                of: None,
            }),
            Expr::Key { segs, span } => key_segments(segs, *span),
            Expr::List { items, .. } => {
                let mut bound = Vec::with_capacity(items.len());
                for item in items {
                    bound.push(self.expression(item)?);
                }
                Ok(BoundExpr::List { items: bound })
            }
            Expr::Map { entries, .. } => self.expression_map(entries),
            _ => self.operation(expr),
        }
    }

    /// Binds an operation expression.
    fn operation(&mut self, expr: &Expr) -> Result<BoundExpr, BindError> {
        match expr {
            Expr::Spread { x, .. } => Ok(BoundExpr::Spread {
                x: Box::new(self.expression(x)?),
            }),
            Expr::Field { name, of, .. } => Ok(BoundExpr::Field {
                name: name.clone(),
                of: match of {
                    Some(of) => Some(Box::new(self.expression(of)?)),
                    None => None,
                },
            }),
            Expr::Call {
                function,
                names,
                span,
                ..
            } if !names.is_empty() && !self.functions.iter().any(|known| &known.name == function) => {
                Err(builtin_named_arguments(function, names, *span))
            }
            Expr::Call {
                function,
                args,
                span,
                ..
            } if function == "exists" && self.allow_sub => self.exists_call(args, *span),
            Expr::Call {
                function,
                args,
                span,
                ..
            } if function == nurt_contracts::bound::CALL_BY_NAME => {
                self.call_by_name(args, *span)
            }
            Expr::Call {
                function,
                args,
                names,
                span,
            } if self.functions.iter().any(|known| &known.name == function) => {
                self.function_call(function, (args, names), *span)
            }
            Expr::Call {
                function,
                args,
                span,
                ..
            } => {
                let function = self.function_name(function, *span);
                let mut bound = Vec::with_capacity(args.len());
                for arg in args {
                    bound.push(match arg {
                        // A value put into a text: `format("{}/x", (run [...]))`.
                        Expr::Sub { p, span } if function == "format" && !self.allow_sub => {
                            self.output_pipeline(p, *span)?
                        }
                        // A duration in words: `ago(2 days)` is `ago(2d)` (`T03`).
                        Expr::Text { .. } | Expr::Ident { .. } if function == "ago" => {
                            let place = Place {
                                command: "ago",
                                param: "duration",
                                per_record: true,
                            };
                            match self.typed_literal(arg, ScalarType::Duration, place) {
                                Some(corrected) => corrected?,
                                None => self.expression(arg)?,
                            }
                        }
                        other => self.expression(other)?,
                    });
                }
                self.check_call(&function, &bound, *span)?;
                Ok(BoundExpr::Call {
                    function,
                    args: bound,
                })
            }
            Expr::Un { op, x, .. } => Ok(BoundExpr::Un {
                op: *op,
                x: Box::new(self.expression(x)?),
            }),
            Expr::Bin { op, l, r, span } => {
                if let Some(key) = self.key_with_hyphen(expr) {
                    return self.expression(&key);
                }
                let bound_l = self.expression(l)?;
                let bound_r = match self.measure_literal(*op, &bound_l, r) {
                    Some(corrected) => corrected?,
                    None => self.right_operand(*op, r)?,
                };
                self.check_operation(*op, (l, &bound_l), (r, &bound_r), *span)?;
                Ok(BoundExpr::Bin {
                    op: *op,
                    l: Box::new(bound_l),
                    r: Box::new(bound_r),
                })
            }
            Expr::Sub { p, span } if self.allow_sub => self.value_pipeline(p, *span),
            Expr::Sub { span, .. } => Err(BindError::new(
                ErrorCode::Type,
                "a sub-pipeline is not an expression; use it as the argument of `verify` or of a parameter of type pipeline",
            )
            .at(*span)),
            _ => Err(unsupported("expression")),
        }
    }

    /// Rejects an operation on a field of a known type and a literal that the
    /// operator cannot take, with the error that evaluating it raises for
    /// every record; the error is placed at the literal, or at the whole
    /// operation when both operands are fields.
    /// Binds `exists <path>` of a condition.
    fn exists_call(&mut self, args: &[Expr], span: Option<Span>) -> Result<BoundExpr, BindError> {
        let [path] = args else {
            return Err(BindError::new(ErrorCode::Arity, "`exists` takes one path").at(span));
        };
        let ty = ParamType::Scalar(ScalarType::Path);
        let place = Place {
            command: "exists",
            param: "path",
            per_record: false,
        };
        let bound = self.value(path, &ty, place)?;
        Ok(BoundExpr::Call {
            function: "exists".to_owned(),
            args: vec![bound],
        })
    }

    /// Checks that the operator is valid for the operands.
    fn check_operation(
        &self,
        op: BinOp,
        left: (&Expr, &BoundExpr),
        right: (&Expr, &BoundExpr),
        span: Option<Span>,
    ) -> Result<(), BindError> {
        let (Some(first), Some(second)) = (self.operand(left.1), self.operand(right.1)) else {
            return Ok(());
        };
        let Some(error) = operation_error(op, first, second, &self.context.local_tz) else {
            return Ok(());
        };
        let at = match (first, second) {
            (Operand::Field(_), Operand::Literal(_)) => expr_span(right.0),
            (Operand::Literal(_), Operand::Field(_)) => expr_span(left.0),
            _ => span,
        };
        let mut error = BindError::from(error).at(at);
        if let Some(fix) = bare_number_fix(op, (first, left.1), (second, right.1)) {
            error = error.fix(fix);
        }
        Err(error)
    }

    /// Rejects a call of a built-in function whose arguments are known and
    /// are refused by the function for every record.
    fn check_call(
        &self,
        function: &str,
        args: &[BoundExpr],
        span: Option<Span>,
    ) -> Result<(), BindError> {
        let operands: Option<Vec<Operand<'_>>> = args.iter().map(|arg| self.operand(arg)).collect();
        let Some(operands) = operands else {
            return Ok(());
        };
        match function_error(function, &operands, &self.context.local_tz) {
            Some(error) => Err(BindError::from(error).at(span)),
            None => Ok(()),
        }
    }

    /// The operand of a bound expression: a field of a known type or a
    /// literal; `None` for everything computed per record.
    fn operand<'e>(&self, expr: &'e BoundExpr) -> Option<Operand<'e>> {
        match expr {
            BoundExpr::Field { name, of: None } => self
                .field_types
                .get(name.as_str())
                .map(|ty| Operand::Field(*ty)),
            BoundExpr::Field { .. }
            | BoundExpr::Ref(_)
            | BoundExpr::Call { .. }
            | BoundExpr::Un { .. }
            | BoundExpr::Bin { .. }
            | BoundExpr::Sub { .. }
            | BoundExpr::Spread { .. } => None,
            literal => Some(Operand::Literal(literal)),
        }
    }

    /// Reads the literal compared with a field of type size or duration as a
    /// value of that type with the rules `T01` to `T08`: `size > 10 MB` is
    /// `size > 10mb`. `None` when the left operand is no such field or the
    /// right operand is no text or bare word.
    fn measure_literal(
        &mut self,
        op: BinOp,
        left: &BoundExpr,
        right: &Expr,
    ) -> Option<Result<BoundExpr, BindError>> {
        if !matches!(right, Expr::Text { .. } | Expr::Ident { .. }) {
            return None;
        }
        let scalar = match op {
            BinOp::Match | BinOp::NotMatch => {
                // A text with the escapes of a regular expression is read by
                // `L24` as the one reading; `T07` reads the other texts.
                let Expr::Text { span, .. } = right else {
                    return None;
                };
                let regex = ParamType::Scalar(ScalarType::Regex);
                if !matches!(self.escape_reading(*span, &regex), Ok(None)) {
                    return None;
                }
                ScalarType::Regex
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                match self.operand(left)? {
                    Operand::Field(ValueType::Size) => ScalarType::Size,
                    Operand::Field(ValueType::Duration) => ScalarType::Duration,
                    Operand::Field(ValueType::Instant) => ScalarType::Instant,
                    _ => return None,
                }
            }
            _ => return None,
        };
        let place = Place {
            command: "",
            param: "",
            per_record: true,
        };
        self.typed_literal(right, scalar, place)
    }

    /// Binds the right operand of an operator; the text with escapes that
    /// follows `~` or `!~` is a regular expression (`L24`).
    fn right_operand(&mut self, op: BinOp, expr: &Expr) -> Result<BoundExpr, BindError> {
        if let (BinOp::Match | BinOp::NotMatch, Expr::Text { span, .. }) = (op, expr) {
            let regex = ParamType::Scalar(ScalarType::Regex);
            if let Some(fix) = self.escape_reading(*span, &regex)? {
                let place = Place {
                    command: "",
                    param: "",
                    per_record: true,
                };
                return match self.escaped(fix, *span, place, false) {
                    Ok(bound) => Ok(bound),
                    Err(Cast::Failed(error)) => Err(error),
                    Err(Cast::Mismatch) => Err(unsupported("expression")),
                };
            }
        }
        self.expression(expr)
    }

    /// Binds the entries of a map expression.
    fn expression_map(&mut self, entries: &[MapEntry]) -> Result<BoundExpr, BindError> {
        let mut bound: Vec<BoundMapEntry> = Vec::with_capacity(entries.len());
        for entry in entries {
            if bound.iter().any(|known| known.k == entry.k) {
                return Err(duplicate_key(entry));
            }
            bound.push(BoundMapEntry {
                k: entry.k.clone(),
                v: self.expression(&entry.v)?,
            });
        }
        Ok(BoundExpr::Map { entries: bound })
    }
}

/// Whether a type has the alternative `text`.
/// Whether a place takes a number, where `a - b` is a subtraction and not a
/// value followed by a flag.
fn takes_number(ty: &ParamType) -> bool {
    ty.alternatives().iter().any(|alternative| {
        matches!(
            alternative,
            ParamType::Scalar(
                ScalarType::Int
                    | ScalarType::Number
                    | ScalarType::Size
                    | ScalarType::Duration
                    | ScalarType::Instant
                    | ScalarType::Range
                    | ScalarType::Expression
                    | ScalarType::Any
            )
        )
    })
}

/// Reports whether the type accepts text.
fn takes_text(ty: &ParamType) -> bool {
    ty.alternatives()
        .iter()
        .any(|alternative| matches!(alternative, ParamType::Scalar(ScalarType::Text)))
}

/// Returns the bound form of a literal constant, folding the negation of a
/// number.
fn constant(expr: &Expr) -> Option<BoundExpr> {
    match expr {
        Expr::Text { v, .. } => Some(BoundExpr::Text { v: v.clone() }),
        Expr::Bytes { v, .. } => Some(BoundExpr::Bytes { v: v.clone() }),
        Expr::Regex { v, flags, .. } => Some(BoundExpr::Regex {
            v: v.clone(),
            flags: flags.clone(),
        }),
        Expr::Int { v, .. } => Some(BoundExpr::Int { v: *v }),
        Expr::Num { v, .. } => Some(BoundExpr::Num { v: *v }),
        Expr::Size { v, .. } => Some(BoundExpr::Size { v: *v }),
        Expr::Dur { v, .. } => Some(BoundExpr::Dur { v: *v }),
        Expr::Bool { v, .. } => Some(BoundExpr::Bool { v: *v }),
        Expr::Null { .. } => Some(BoundExpr::Null),
        Expr::Range { lo, hi, .. } => Some(BoundExpr::Range { lo: *lo, hi: *hi }),
        Expr::Un {
            op: UnOp::Neg, x, ..
        } => negated_number(x),
        _ => None,
    }
}

/// Returns the bound form of the negation of a number literal, or `None` for
/// another operand and for an integer whose negation overflows.
fn negated_number(operand: &Expr) -> Option<BoundExpr> {
    match operand {
        Expr::Int { v, .. } => v.checked_neg().map(|v| BoundExpr::Int { v }),
        Expr::Num { v, .. } => Some(BoundExpr::Num { v: -v }),
        _ => None,
    }
}

/// Whether the expression computes a value from a named result, a loop
/// variable or a parameter: its type is checked when the value is known.
/// Error for a text with inserted values (`"{@x}"`, the call of `format`)
/// in a place that reads the text as code: the statements of `sql`, the line
/// of a shell of `run`, and a regular expression. Inserted into one of them a
/// value would be read as syntax; each place has a form that passes the value
/// as data.
fn inserted_text_problem(expr: &Expr, ty: &ParamType, place: Place<'_>) -> Option<BindError> {
    let Expr::Call {
        function,
        args,
        span,
        ..
    } = expr
    else {
        return None;
    };
    if function != "format" {
        return None;
    }
    let (what, fix) = if place.command == "sql" && place.param == "query" {
        (
            "the statements of `sql`",
            "pass the value as a placeholder: `sql \"/home/user/app/data.db\" \"select * from t where id = ?\" params: [@id]`",
        )
    } else if place.command == "run" && place.param == "command" && matches!(ty, ParamType::List(_))
    {
        (
            "the line of a shell of `run`",
            "write the arguments as a list: `run [\"program\", @argument]`",
        )
    } else if ty
        .alternatives()
        .iter()
        .any(|alternative| matches!(alternative, ParamType::Scalar(ScalarType::Regex)))
        && !args.iter().skip(1).all(is_regex_escaped)
    {
        (
            "a regular expression",
            "escape the value: `format(\"^{}$\", regex_escape(@name))`",
        )
    } else {
        return None;
    };
    Some(
        BindError::new(
            ErrorCode::Type,
            format!("a text with inserted values is not accepted in {what}: a value could be read as code"),
        )
        .at(*span)
        .fix(fix),
    )
}

/// Whether a place takes a text or a path, which the output of a pipeline in
/// parentheses can fill: `run ["git", "checkout", (git.branch current: true
/// |> select name)]`.
fn takes_output(ty: &ParamType) -> bool {
    ty.alternatives().iter().any(|alternative| {
        matches!(
            alternative,
            ParamType::Scalar(ScalarType::Text | ScalarType::Path)
        )
    })
}

/// Whether an argument of `format` is a call of `regex_escape`.
fn is_regex_escaped(arg: &Expr) -> bool {
    matches!(arg, Expr::Call { function, .. } if function == "regex_escape")
}

/// Whether the expression joins texts with `+`: `"evaluate " + "1 + 1"`,
/// a text computed when the program runs.
fn is_text_join(expr: &Expr) -> bool {
    match expr {
        Expr::Text { .. } => true,
        Expr::Bin {
            op: BinOp::Add,
            l,
            r,
            ..
        } => is_text_join(l) && is_text_join(r),
        _ => false,
    }
}

/// Reports whether the expression is computed from names.
fn is_computed_from_names(expr: &Expr) -> bool {
    match expr {
        Expr::Ref(_) => false,
        Expr::Bin { l, r, .. } => mentions_name(l) || mentions_name(r),
        Expr::Un { x, .. } => mentions_name(x),
        Expr::Call { args, .. } => args.iter().any(mentions_name),
        Expr::Field { of: Some(of), .. } => mentions_name(of),
        _ => false,
    }
}

/// Reports whether the expression mentions a name.
fn mentions_name(expr: &Expr) -> bool {
    match expr {
        // The value of a pipeline in parentheses is computed like a name.
        Expr::Ref(_) | Expr::Sub { .. } => true,
        Expr::Bin { l, r, .. } => mentions_name(l) || mentions_name(r),
        Expr::Un { x, .. } | Expr::Spread { x, .. } => mentions_name(x),
        Expr::Call { args, .. } => args.iter().any(mentions_name),
        Expr::Field { of: Some(of), .. } => mentions_name(of),
        Expr::List { items, .. } => items.iter().any(mentions_name),
        _ => false,
    }
}

/// Reports whether the expression is a record expression.
fn is_record_expression(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Bin { .. } | Expr::Field { .. } | Expr::Call { .. } | Expr::Un { op: UnOp::Not, .. }
    )
}

/// Casts the expression to text.
fn text(expr: &Expr) -> CastResult {
    match expr {
        Expr::Text { v, .. } => Ok(BoundExpr::Text { v: v.clone() }),
        _ => Err(Cast::Mismatch),
    }
}

/// Binds a bytes literal `b"..."` to a value of type `bytes`; a text is a
/// mismatch, whose error carries the program that writes it as bytes.
fn bytes(expr: &Expr) -> CastResult {
    match expr {
        Expr::Bytes { v, .. } => Ok(BoundExpr::Bytes { v: v.clone() }),
        _ => Err(Cast::Mismatch),
    }
}

/// Casts the expression to an integer.
fn integer(expr: &Expr) -> CastResult {
    match constant(expr) {
        Some(value @ BoundExpr::Int { .. }) => Ok(value),
        _ => Err(Cast::Mismatch),
    }
}

/// Casts the expression to a number.
fn number(expr: &Expr) -> CastResult {
    match constant(expr) {
        Some(value @ (BoundExpr::Int { .. } | BoundExpr::Num { .. })) => Ok(value),
        _ => Err(Cast::Mismatch),
    }
}

/// Casts the expression to a boolean.
fn boolean(expr: &Expr) -> CastResult {
    match expr {
        Expr::Bool { v, .. } => Ok(BoundExpr::Bool { v: *v }),
        _ => Err(Cast::Mismatch),
    }
}

/// Casts the expression to a glob.
fn glob(expr: &Expr, place: Place<'_>) -> CastResult {
    let Expr::Text { v, span } = expr else {
        return Err(Cast::Mismatch);
    };
    match globset::Glob::new(v) {
        Ok(_) if !v.is_empty() => Ok(BoundExpr::Glob { v: v.clone() }),
        Ok(_) => Err(Cast::Failed(
            BindError::new(
                ErrorCode::InvalidValue,
                format!(
                    "`{}` needs a non-empty pattern; write \"**\" for every name",
                    place.param
                ),
            )
            .at(*span),
        )),
        Err(error) => Err(Cast::Failed(
            BindError::new(
                ErrorCode::InvalidValue,
                format!("pattern `{v}` of `{}` is not valid: {error}", place.param),
            )
            .at(*span)
            .found(v.clone()),
        )),
    }
}

/// Casts the expression to a regular expression.
fn regex(expr: &Expr) -> CastResult {
    match expr {
        Expr::Regex { v, flags, .. } => Ok(BoundExpr::Regex {
            v: v.clone(),
            flags: flags.clone(),
        }),
        _ => Err(Cast::Mismatch),
    }
}

/// Casts the expression to a size.
fn size(expr: &Expr) -> CastResult {
    match expr {
        Expr::Size { v, .. } => Ok(BoundExpr::Size { v: *v }),
        Expr::Text { v, .. } => size_bytes(v)
            .map(|v| BoundExpr::Size { v })
            .ok_or(Cast::Mismatch),
        _ => Err(Cast::Mismatch),
    }
}

/// Casts the expression to a duration.
fn duration(expr: &Expr) -> CastResult {
    match expr {
        Expr::Dur { v, .. } => Ok(BoundExpr::Dur { v: *v }),
        Expr::Text { v, .. } => duration_ms(v)
            .map(|v| BoundExpr::Dur { v })
            .ok_or(Cast::Mismatch),
        _ => Err(Cast::Mismatch),
    }
}

/// Casts the expression to a percentage.
fn percent(expr: &Expr) -> CastResult {
    match expr {
        Expr::Text { v, .. } if is_percent(v) => Ok(BoundExpr::Text { v: v.clone() }),
        _ => Err(Cast::Mismatch),
    }
}

/// Casts the expression to a key.
fn key(expr: &Expr, place: Place<'_>) -> CastResult {
    match expr {
        Expr::Text { v, span } => match KeyPath::parse(v) {
            Ok(path) => Ok(BoundExpr::Key {
                v: path.to_string(),
            }),
            Err(error) => Err(Cast::Failed(
                BindError::new(
                    ErrorCode::KeySyntax,
                    format!("key `{v}` of `{}` is not valid: {error}", place.param),
                )
                .at(*span)
                .found(v.clone()),
            )),
        },
        Expr::Key { segs, span } => Ok(key_segments(segs, *span)?),
        _ => Err(Cast::Mismatch),
    }
}

/// Binds the segments of a key.
fn key_segments(segs: &[KeySeg], span: Option<Span>) -> Result<BoundExpr, BindError> {
    KeyPath::from_key_segs(segs)
        .map(|path| BoundExpr::Key {
            v: path.to_string(),
        })
        .map_err(|error| {
            BindError::new(
                ErrorCode::KeySyntax,
                format!("structured key is not valid: {error}"),
            )
            .at(span)
        })
}

/// Casts the expression to a range.
fn range(expr: &Expr) -> CastResult {
    match expr {
        Expr::Ident { v, .. } if v == ALL_RANGE => Ok(BoundExpr::Range { lo: None, hi: None }),
        _ => match constant(expr) {
            Some(BoundExpr::Int { v }) => Ok(BoundExpr::Range {
                lo: Some(v),
                hi: Some(v),
            }),
            Some(value @ BoundExpr::Range { .. }) => Ok(value),
            _ => Err(Cast::Mismatch),
        },
    }
}

/// Creates the error of a path problem.
fn path_error(text: &str, problem: PathProblem, span: Option<Span>, place: Place<'_>) -> BindError {
    let error = match problem {
        PathProblem::Empty => BindError::new(
            ErrorCode::InvalidValue,
            format!("`{}` needs a path, not an empty text", place.param),
        ),
        PathProblem::Relative => BindError::new(
            ErrorCode::PathRelative,
            format!(
                "relative path `{text}` needs the call parameter base; write an absolute path or give base"
            ),
        ),
        PathProblem::NoHome => BindError::new(
            ErrorCode::PathRelative,
            format!(
                "path `{text}` starts with `~` and the home directory is not known; write an absolute path"
            ),
        ),
        PathProblem::Foreign(reason) => BindError::new(
            ErrorCode::PathForeign,
            format!("path `{text}` does not fit this system: {reason}"),
        ),
    };
    error.at(span).found(text.to_owned()).help("paths")
}

/// Creates the error of a duplicate key.
fn duplicate_key(entry: &MapEntry) -> BindError {
    BindError::new(
        ErrorCode::InvalidValue,
        format!(
            "key `{}` is given twice in the map; keep one entry",
            entry.k
        ),
    )
    .at(entry.span)
    .found(entry.k.clone())
}

/// The dotted name and the span of a name or of a chain of field reads of
/// names, `session.changes`; `None` for any other expression.
fn dotted_name(expr: &Expr) -> Option<(String, Option<Span>)> {
    match expr {
        Expr::Ident { v, span } => Some((v.clone(), *span)),
        Expr::Field {
            name,
            of: None,
            span,
        } => Some((name.clone(), *span)),
        Expr::Field {
            name,
            of: Some(of),
            span,
        } => {
            let (head, _) = dotted_name(of)?;
            Some((format!("{head}.{name}"), *span))
        }
        _ => None,
    }
}

/// The paths of the `git` commands that resolve a relative path against the
/// root of their repository, as `git add calc.py` and `git log -- calc.py` do,
/// also with the call parameter base; `.` is the whole working tree.
fn names_paths_of_a_repository(place: Place<'_>) -> bool {
    REPOSITORY_PATHS.contains(&(place.command, place.param))
}

/// The commands and their parameters whose paths lie inside the repository.
const REPOSITORY_PATHS: [(&str, &str); 7] = [
    ("git.stage", "paths"),
    ("git.restore", "paths"),
    ("git.commit", "paths"),
    ("git.review", "paths"),
    ("git.log", "path"),
    ("git.show", "paths"),
    ("git.show", "file"),
];

/// A parameter that names a field of records other than the input of the
/// stage, such as `right_on` of `join`, which names a field of the right
/// side: the input records do not check it.
fn names_a_field_of_another_stream(place: Place<'_>) -> bool {
    place.command == "join" && place.param == "right_on"
}

/// The field written with a hyphen in its name, `content-type` or
/// `headers.content-type`, which the parser reads as a subtraction: the
/// words are joined by single hyphens with no space around them. `None` for
/// a subtraction written with spaces or of other values.
fn hyphenated_field(expr: &Expr) -> Option<Expr> {
    let Expr::Bin {
        op: BinOp::Sub,
        l,
        r,
        span,
    } = expr
    else {
        return None;
    };
    let Expr::Ident { v: tail, .. } = r.as_ref() else {
        return None;
    };
    if !joined_by_hyphen(l, r) {
        return None;
    }
    let left = match l.as_ref() {
        Expr::Bin { .. } => hyphenated_field(l)?,
        other => other.clone(),
    };
    match left {
        Expr::Ident { v, .. } => Some(Expr::Ident {
            v: format!("{v}-{tail}"),
            span: *span,
        }),
        Expr::Field { name, of, .. } => Some(Expr::Field {
            name: format!("{name}-{tail}"),
            of,
            span: *span,
        }),
        _ => None,
    }
}

/// The refusal of `-flag`, a flag of another shell written for a command
/// that has no parameter written as a flag, with `program` as its fix when
/// there is one.
fn foreign_flag(
    flag: &str,
    span: Option<Span>,
    place: Place<'_>,
    program: Option<String>,
) -> BindError {
    let flagged = BindError::new(
        ErrorCode::Uncorrectable,
        format!(
            "`-{flag}` is a flag of another shell; `{}` has no parameter written as a flag",
            place.command
        ),
    )
    .at(span)
    .found(format!("-{flag}"))
    .help(place.command.to_owned());
    match program {
        Some(program) => flagged.fix(program),
        None => flagged,
    }
}

/// Creates the error of an expression that does not fit the type.
fn type_error(expr: &Expr, ty: &ParamType, place: Place<'_>) -> BindError {
    let accepted: Vec<String> = ty.alternatives().iter().map(ToString::to_string).collect();
    BindError::new(
        ErrorCode::Type,
        format!(
            "`{}` of `{}` takes {ty}, not {}",
            place.param,
            place.command,
            expr_kind(expr)
        ),
    )
    .at(expr_span(expr))
    .expected(&accepted)
    .found(expr_kind(expr))
    .help(place.command.to_owned())
}

/// The comparison of a `size` or `duration` field with an integer literal
/// rewritten with a unit: a bare number is bytes or seconds only when the
/// program says so (`size == 0` becomes `size == 0b`).
fn bare_number_fix(
    op: BinOp,
    left: (Operand<'_>, &BoundExpr),
    right: (Operand<'_>, &BoundExpr),
) -> Option<String> {
    let (field, number, field_first) = match (left, right) {
        (
            (Operand::Field(ty), BoundExpr::Field { name, .. }),
            (Operand::Literal(_), BoundExpr::Int { v }),
        ) => ((ty, name), v, true),
        (
            (Operand::Literal(_), BoundExpr::Int { v }),
            (Operand::Field(ty), BoundExpr::Field { name, .. }),
        ) => ((ty, name), v, false),
        _ => return None,
    };
    let unit = match field.0 {
        ValueType::Size => "b",
        ValueType::Duration => "s",
        _ => return None,
    };
    let (name, symbol) = (field.1, op.as_str());
    Some(if field_first {
        format!("{name} {symbol} {number}{unit}")
    } else {
        format!("{number}{unit} {symbol} {name}")
    })
}

/// Error for a named argument in a call of a built-in function: the built-in
/// functions take their arguments by position.
fn builtin_named_arguments(function: &str, names: &[String], span: Option<Span>) -> BindError {
    let name = names.first().map_or("", String::as_str);
    BindError::new(
        ErrorCode::UnknownParam,
        format!(
            "the built-in function `{function}` takes positional arguments only and has no parameter `{name}`; \
             write the arguments without names, or call a function defined with `define`, which has named parameters"
        ),
    )
    .at(span)
    .found(name)
}

/// Whether the type takes a path: the scalar `path`, a list of it or a union
/// with it.
fn takes_path(ty: &ParamType) -> bool {
    match ty {
        ParamType::Scalar(ScalarType::Path) => true,
        ParamType::List(inner) => takes_path(inner),
        ParamType::Union(alternatives) => alternatives.iter().any(takes_path),
        _ => false,
    }
}

/// Returns the source range of an expression.
pub(crate) fn expr_span(expr: &Expr) -> Option<Span> {
    match expr {
        Expr::Ref(reference) => reference.span,
        Expr::Text { span, .. }
        | Expr::Bytes { span, .. }
        | Expr::Ident { span, .. }
        | Expr::Regex { span, .. }
        | Expr::Int { span, .. }
        | Expr::Num { span, .. }
        | Expr::Size { span, .. }
        | Expr::Dur { span, .. }
        | Expr::Bool { span, .. }
        | Expr::Null { span }
        | Expr::Key { span, .. }
        | Expr::List { span, .. }
        | Expr::Map { span, .. }
        | Expr::Spread { span, .. }
        | Expr::Field { span, .. }
        | Expr::Call { span, .. }
        | Expr::Un { span, .. }
        | Expr::Bin { span, .. }
        | Expr::Range { span, .. }
        | Expr::Sub { span, .. } => *span,
        _ => None,
    }
}

/// Casts an expression to a scalar type whose cast depends on the expression
/// and the place alone; `None` for a type whose cast needs the binder.
fn plain_scalar(expr: &Expr, scalar: ScalarType, place: Place<'_>) -> Option<CastResult> {
    Some(match scalar {
        ScalarType::Text => text(expr),
        ScalarType::Bytes => bytes(expr),
        ScalarType::Int => integer(expr),
        ScalarType::Number => number(expr),
        ScalarType::Bool => boolean(expr),
        ScalarType::Glob => glob(expr, place),
        ScalarType::Regex => regex(expr),
        ScalarType::Size => size(expr),
        ScalarType::Duration => duration(expr),
        ScalarType::Percent => percent(expr),
        ScalarType::Key => key(expr, place),
        ScalarType::Range => range(expr),
        _ => return None,
    })
}

/// Returns the name of the kind of a literal, with its article; `None` for
/// an expression that is not a literal.
fn literal_kind(expr: &Expr) -> Option<&'static str> {
    Some(match expr {
        Expr::Text { .. } => "a text",
        Expr::Bytes { .. } => "a bytes literal",
        Expr::Ident { .. } => "a bare word",
        Expr::Regex { .. } => "a regular expression",
        Expr::Int { .. } => "an integer",
        Expr::Num { .. } => "a number",
        Expr::Size { .. } => "a size",
        Expr::Dur { .. } => "a duration",
        Expr::Bool { .. } => "a boolean",
        Expr::Null { .. } => "null",
        Expr::Key { .. } => "a key",
        _ => return None,
    })
}

/// Returns the name of the kind of an expression, with its article, for the messages of type errors.
fn expr_kind(expr: &Expr) -> &'static str {
    if let Some(kind) = literal_kind(expr) {
        return kind;
    }
    match expr {
        Expr::Ref(_) => "a reference",
        Expr::List { .. } => "a list",
        Expr::Map { .. } => "a map",
        Expr::Spread { .. } => "a spread",
        Expr::Field { .. } => "a field",
        Expr::Call { .. } => "a function call",
        Expr::Un { .. } | Expr::Bin { .. } => "an expression",
        Expr::Range { .. } => "a range",
        Expr::Sub { .. } => "a sub-pipeline",
        _ => "an unknown node",
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
