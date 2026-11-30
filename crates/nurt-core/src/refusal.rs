// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::refusal
// Responsibility:   Programs offered with a refusal of a change.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.0, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Programs offered with a refusal of a change.
//!
//! Every refusal of the engine carries a `fix`, a program ready to be sent
//! again, or an `expected` list. The refusals of a change in stage 5 that
//! name no program (`E_EXISTS`, `E_NOT_FOUND`) get theirs here, because only
//! the engine holds the text of the program: the same program with the
//! parameter that resolves the conflict, or with the path of the nearest entry
//! of the directory that exists.
//!
//! An `E_UNKNOWN_FIELD` about a field that the records of another shape of the
//! same command have gets the program with the parameter that selects that
//! shape. The shapes are data of the catalog (`shape` of a parameter), not a
//! list of commands in the code.

use std::path::{Component, Path, PathBuf};

use nurt_contracts::ast::{Arg, AstDocument, Expr, Head, Stage, Statement};
use nurt_contracts::bound::BoundHead;
use nurt_contracts::envelope::Request;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::fs::{AbsPath, Follow, Fs};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_contracts::record::TypedRecord;
use nurt_contracts::report::Report;
use nurt_contracts::spec::{IoSpec, ParamType, ScalarType};
use nurt_contracts::value::RecordKind;
use serde_json::json;

use crate::defaults::value_text;
use crate::engine::{Engine, Prepared, nested_pipelines, request_config};
use crate::frontend::Compiled;

/// Parameters that decide what happens to an existing target.
const CONFLICT_PARAMS: [&str; 2] = ["mode", "on_conflict"];

/// Value of a conflict parameter that replaces the existing target.
const OVERWRITE: &str = "overwrite";

/// Value of the conflict parameter of `write` that extends the target.
const APPEND: &str = "append";

/// Largest edit distance, between names compared in lower case, at which an
/// entry of a directory is offered for a path that does not exist.
const MAX_NAME_DISTANCE: usize = 2;

impl Engine {
    /// Gives the `E_EXISTS`, `E_NOT_FOUND` or `E_UNKNOWN_FIELD` of the report
    /// that has no `fix` the programs that resolve it. The report stays as it
    /// is when the program cannot be read again or has no such program.
    pub(crate) fn add_refusal_fix(
        &self,
        report: &mut Report,
        compiled: &Compiled,
        request: &Request,
        prepared: &Prepared,
    ) {
        let Some(error) = report.error.as_ref() else {
            return;
        };
        let code = error.code();
        let refusals = [
            ErrorCode::Exists,
            ErrorCode::NotFound,
            ErrorCode::UnknownField,
        ];
        if !error.fix.is_empty() || !refusals.contains(&code) {
            return;
        }
        let Some(text) = compiled.ran.clone().or_else(|| request.program.clone()) else {
            return;
        };
        let config = request_config(prepared);
        let Ok(corrected) = self.inner.frontend.correct(&text, None, &config) else {
            return;
        };
        let mut document = corrected.ast;
        document.meta = None;
        let base = prepared
            .options
            .base
            .clone()
            .or_else(|| config.scope.base.clone());
        if code == ErrorCode::UnknownField {
            let fix = error
                .found
                .as_deref()
                .and_then(|field| self.shape_fix(&document, compiled, field));
            if let (Some(fix), Some(error)) = (fix, report.error.as_mut()) {
                error.message = format!(
                    "{}; `{}` returns records with it when `{}` is `{}`",
                    error.message, fix.command, fix.param, fix.value
                );
                error.fix.push(fix.program);
                error.details.insert(
                    "shape".to_owned(),
                    json!({"command": fix.command, "param": fix.param, "value": fix.value}),
                );
                if error.expected.is_none() {
                    error.expected = Some(json!(fix.current));
                }
            }
            return;
        }
        let fixes = if code == ErrorCode::Exists {
            self.exists_fixes(&document, &report.kind)
        } else {
            self.missing_fixes(&document, &report.kind, error, base.as_deref())
        };
        if let Some(error) = report.error.as_mut() {
            error.fix.extend(fixes);
        }
    }

    /// The program with the parameter that selects the shape of records that
    /// has `field`, taken from the `shape` of the parameters of the command
    /// that produced the records; `None` when no parameter selects such a
    /// shape or the parameter already has that value.
    fn shape_fix(
        &self,
        document: &AstDocument,
        compiled: &Compiled,
        field: &str,
    ) -> Option<ShapeFix> {
        let mut pipelines = Vec::new();
        nested_pipelines(&compiled.bound.program.statements, &mut pipelines);
        for pipeline in pipelines {
            let BoundHead::Stage(stage) = &pipeline.head else {
                continue;
            };
            let Some(spec) = self.inner.registry.command(&stage.name) else {
                continue;
            };
            for param in &spec.params {
                let Some(shape) = &param.shape else {
                    continue;
                };
                let current = stage
                    .args
                    .iter()
                    .find(|arg| arg.name == param.name)
                    .and_then(value_text);
                let has: Vec<&str> = shape.output.iter().flat_map(kind_fields).collect();
                if current.as_deref() == Some(shape.value.as_str()) || !has.contains(&field) {
                    continue;
                }
                let value = literal_for(&param.ty, &shape.value)?;
                let mut copy = document.clone();
                let location = locate_all(&copy)
                    .into_iter()
                    .find(|location| stage_name(&copy, *location) == Some(stage.name.as_str()))?;
                set_param(stage_at_mut(&mut copy, location)?, &param.name, value);
                return Some(ShapeFix {
                    program: self.print_program(&copy)?,
                    command: stage.name.clone(),
                    param: param.name.clone(),
                    value: shape.value.clone(),
                    current: spec.output.iter().flat_map(kind_fields).collect(),
                });
            }
        }
        None
    }

    /// The program with the conflict parameter of the command set to
    /// `overwrite`, and for `write` also the one that sets `append`.
    fn exists_fixes(&self, document: &AstDocument, command: &str) -> Vec<String> {
        let Some(spec) = self.inner.registry.command(command) else {
            return Vec::new();
        };
        let Some(param) = spec.params.iter().find(|param| {
            CONFLICT_PARAMS.contains(&param.name.as_str())
                && param.ty.enum_values().contains(&OVERWRITE)
        }) else {
            return Vec::new();
        };
        let mut values = vec![OVERWRITE];
        if command == "write" && param.ty.enum_values().contains(&APPEND) {
            values.push(APPEND);
        }
        values
            .into_iter()
            .filter_map(|value| {
                let mut copy = document.clone();
                let location = locate_all(&copy)
                    .into_iter()
                    .find(|location| stage_name(&copy, *location) == Some(command))?;
                let stage = stage_at_mut(&mut copy, location)?;
                set_param(
                    stage,
                    &param.name,
                    Expr::Ident {
                        v: value.to_owned(),
                        span: None,
                    },
                );
                self.print_program(&copy)
            })
            .collect()
    }

    /// The program that creates the missing parent directory of a write, or
    /// the program with the path of the nearest existing entry of the
    /// directory in which the path ends.
    fn missing_fixes(
        &self,
        document: &AstDocument,
        command: &str,
        error: &Error,
        base: Option<&str>,
    ) -> Vec<String> {
        if command == "write"
            && error.message.contains("`parents: true`")
            && self
                .inner
                .registry
                .command(command)
                .is_some_and(|spec| spec.param("parents").is_some())
        {
            let mut copy = document.clone();
            let Some(location) = locate_all(&copy)
                .into_iter()
                .find(|location| stage_name(&copy, *location) == Some(command))
            else {
                return Vec::new();
            };
            let Some(stage) = stage_at_mut(&mut copy, location) else {
                return Vec::new();
            };
            set_param(
                stage,
                "parents",
                Expr::Bool {
                    v: true,
                    span: None,
                },
            );
            return self.print_program(&copy).into_iter().collect();
        }
        let missing = error
            .details
            .get("path")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .or_else(|| {
                error
                    .found
                    .as_deref()
                    .and_then(|found| found.split(", ").next())
                    .map(str::to_owned)
            });
        let Some(missing) = missing else {
            return Vec::new();
        };
        let Some(nearest) = self.nearest_existing(&missing) else {
            return Vec::new();
        };
        let mut copy = document.clone();
        let mut replaced = false;
        for location in locate_all(&copy) {
            if let Some(stage) = stage_at_mut(&mut copy, location) {
                for arg in &mut stage.args {
                    replaced |= replace_path(&mut arg.value, &missing, &nearest, base);
                }
            }
        }
        if replaced {
            self.print_program(&copy).into_iter().collect()
        } else {
            Vec::new()
        }
    }

    /// The path that replaces the first component of `missing` that does not
    /// exist by the entry of its directory that is nearest to it, and that
    /// exists as a whole; `None` when there is no such entry.
    fn nearest_existing(&self, missing: &str) -> Option<String> {
        let fs = self.inner.fs.as_deref()?;
        let mut current = PathBuf::new();
        let mut components = Path::new(missing).components();
        while let Some(component) = components.next() {
            let next = current.join(component.as_os_str());
            if matches!(component, Component::Prefix(_) | Component::RootDir) || exists(fs, &next) {
                current = next;
                continue;
            }
            let name = component.as_os_str().to_string_lossy().into_owned();
            let nearest = nearest_name(fs, &current, &name)?;
            let mut fixed = current.join(nearest);
            for rest in components {
                fixed.push(rest.as_os_str());
            }
            return exists(fs, &fixed)
                .then(|| {
                    AbsPath::new(fixed)
                        .ok()
                        .map(|path| path.to_language_string())
                })
                .flatten();
        }
        None
    }

    /// Prints a program in variant A without the trailing line break.
    fn print_program(&self, document: &AstDocument) -> Option<String> {
        self.inner
            .frontend
            .print(document, SyntaxVariant::A)
            .ok()
            .map(|text| text.trim_end().to_owned())
    }
}

/// The program and the facts of the fix of an `E_UNKNOWN_FIELD`.
struct ShapeFix {
    program: String,
    command: String,
    param: String,
    value: String,
    /// Fields of the records the command returns by default.
    current: Vec<&'static str>,
}

/// Names of the fields of a record kind; empty for a kind without a typed
/// structure.
fn kind_fields(kind: &IoSpec) -> Vec<&'static str> {
    let IoSpec::Record(name) = kind else {
        return Vec::new();
    };
    name.parse::<RecordKind>()
        .ok()
        .and_then(TypedRecord::field_types)
        .map(|fields| fields.iter().map(|&(field, _)| field).collect())
        .unwrap_or_default()
}

/// The literal of a parameter of type `ty` that writes `value`.
fn literal_for(ty: &ParamType, value: &str) -> Option<Expr> {
    if matches!(ty, ParamType::Scalar(ScalarType::Bool)) {
        return value
            .parse::<bool>()
            .ok()
            .map(|v| Expr::Bool { v, span: None });
    }
    if ty.enum_values().contains(&value) {
        return Some(Expr::Ident {
            v: value.to_owned(),
            span: None,
        });
    }
    if matches!(ty, ParamType::Scalar(ScalarType::Int)) {
        return value
            .parse::<i64>()
            .ok()
            .map(|v| Expr::Int { v, span: None });
    }
    Some(Expr::Text {
        v: value.to_owned(),
        span: None,
    })
}

/// Whether the entry exists, without following a link.
fn exists(fs: &dyn Fs, path: &Path) -> bool {
    AbsPath::new(path)
        .ok()
        .is_some_and(|path| fs.metadata(&path, Follow::NoFollow).is_ok())
}

/// The entry of `directory` whose name, in lower case, is within
/// [`MAX_NAME_DISTANCE`] of `name` in lower case and nearest to it; among
/// equally near entries the first in lexicographic order of the names as
/// stored. An entry whose distance is not smaller than the length of the name
/// is not offered.
fn nearest_name(fs: &dyn Fs, directory: &Path, name: &str) -> Option<String> {
    let wanted = name.to_lowercase();
    let length = wanted.chars().count();
    let entries = fs.read_dir(&AbsPath::new(directory).ok()?).ok()?;
    let mut best: Option<(usize, String)> = None;
    for entry in entries.flatten() {
        let candidate = entry.name.to_string_lossy().into_owned();
        if candidate == name {
            continue;
        }
        let distance = edit_distance(&wanted, &candidate.to_lowercase());
        if distance > MAX_NAME_DISTANCE || distance >= length {
            continue;
        }
        let better = best
            .as_ref()
            .is_none_or(|(known, kept)| (distance, &candidate) < (*known, kept));
        if better {
            best = Some((distance, candidate));
        }
    }
    best.map(|(_, name)| name)
}

/// Edit distance of two texts: insertions, deletions and substitutions of
/// one character.
fn edit_distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (index, character) in left.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = index + 1;
        for (column, other) in right.iter().enumerate() {
            let above = row[column + 1];
            row[column + 1] = if character == *other {
                diagonal
            } else {
                diagonal.min(above).min(row[column]) + 1
            };
            diagonal = above;
        }
    }
    row[right.len()]
}

/// Where a stage stands in a document: the statement and, for a stage after
/// the head, its position among the stages.
#[derive(Debug, Clone, Copy)]
struct Location {
    statement: usize,
    stage: Option<usize>,
}

/// Places of the stages of the pipelines and `let` bindings of the top level.
fn locate_all(document: &AstDocument) -> Vec<Location> {
    let mut found = Vec::new();
    for (statement, node) in document.program.statements.iter().enumerate() {
        let pipeline = match node {
            Statement::Pipeline(pipeline) => pipeline,
            Statement::Let(binding) => &binding.value,
            _ => continue,
        };
        if matches!(pipeline.head, Head::Stage(_)) {
            found.push(Location {
                statement,
                stage: None,
            });
        }
        for stage in 0..pipeline.stages.len() {
            found.push(Location {
                statement,
                stage: Some(stage),
            });
        }
    }
    found
}

/// The stage at `location`.
fn stage_at(document: &AstDocument, location: Location) -> Option<&Stage> {
    let pipeline = match document.program.statements.get(location.statement)? {
        Statement::Pipeline(pipeline) => pipeline,
        Statement::Let(binding) => &binding.value,
        _ => return None,
    };
    match location.stage {
        None => match &pipeline.head {
            Head::Stage(stage) => Some(stage),
            _ => None,
        },
        Some(position) => pipeline.stages.get(position),
    }
}

/// The stage at `location`, to be changed.
fn stage_at_mut(document: &mut AstDocument, location: Location) -> Option<&mut Stage> {
    let pipeline = match document.program.statements.get_mut(location.statement)? {
        Statement::Pipeline(pipeline) => pipeline,
        Statement::Let(binding) => &mut binding.value,
        _ => return None,
    };
    match location.stage {
        None => match &mut pipeline.head {
            Head::Stage(stage) => Some(stage),
            _ => None,
        },
        Some(position) => pipeline.stages.get_mut(position),
    }
}

/// Name of the stage at `location`.
fn stage_name(document: &AstDocument, location: Location) -> Option<&str> {
    stage_at(document, location).map(|stage| stage.name.as_str())
}

/// Sets a named argument of a stage, replacing the one written.
fn set_param(stage: &mut Stage, name: &str, value: Expr) {
    stage.args.retain(|arg| arg.name.as_deref() != Some(name));
    stage.args.push(Arg {
        name: Some(name.to_owned()),
        value,
        span: None,
    });
}

/// Replaces the text that names `missing`, as written or relative to `base`,
/// by `nearest`; a relative text stays relative when `nearest` lies under
/// `base`. Returns whether a text was replaced.
fn replace_path(expr: &mut Expr, missing: &str, nearest: &str, base: Option<&str>) -> bool {
    match expr {
        Expr::Text { v, .. } => {
            let written = Path::new(v.as_str());
            let resolved = if written.is_absolute() {
                written.to_path_buf()
            } else if let Some(base) = base {
                Path::new(base).join(written)
            } else {
                return false;
            };
            if resolved != Path::new(missing) {
                return false;
            }
            let replacement = match base {
                Some(base) if !written.is_absolute() => {
                    Path::new(nearest).strip_prefix(base).map_or_else(
                        |_| nearest.to_owned(),
                        |rest| rest.to_string_lossy().into_owned(),
                    )
                }
                _ => nearest.to_owned(),
            };
            *v = replacement;
            true
        }
        Expr::List { items, .. } => items.iter_mut().fold(false, |any, item| {
            replace_path(item, missing, nearest, base) | any
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_the_edit_distance() {
        assert_eq!(edit_distance("config", "config"), 0);
        assert_eq!(edit_distance("config", "confg"), 1);
        assert_eq!(edit_distance("config", "cnofig"), 2);
        assert_eq!(edit_distance("", "ab"), 2);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
