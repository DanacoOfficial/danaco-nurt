// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::recipe::expand
// Responsibility:   Replaces a call of `recipe` with `action: run` by the program of the recipe.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Replaces a call of `recipe` with `action: run` by the program of the
//! recipe.
//!
//! The replacement happens after the call is compiled and before anything is
//! planned. The program of the recipe is compiled again with the same
//! configuration, corrections and call parameters, then planned, approved,
//! recorded and limited like a program that the caller wrote, so a recipe
//! never has rights or limits of its own. The values of `with` reach the
//! program as the values of its `params { … }` declaration, bound by the
//! binder to the declared types; the text of the program is never built from
//! them.
//!
//! A recipe may be run by another recipe whose whole program is such a call.
//! The chain is limited to [`MAX_DEPTH`] recipes and a recipe that is already
//! in the chain is refused, so a recipe cannot run itself without end.

use std::path::PathBuf;

use nurt_contracts::bound::{
    BoundArg, BoundDocument, BoundExpr, BoundHead, BoundStage, BoundStatement,
};
use nurt_contracts::envelope::Response;
use nurt_contracts::error::{Error, ErrorCode, Stage};
use serde_json::{Map, Value as Json};

use super::stage::{Action, COMMAND, run_inside_program};
use super::store::{Found, Locations, Scope, invalid};
use crate::engine::{Engine, Prepared, nested_pipelines};
use crate::frontend::Compiled;

/// Most recipes that run one another in a chain.
pub(crate) const MAX_DEPTH: usize = 8;

/// A recipe that a call ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Used {
    /// Name of the recipe.
    pub(crate) name: String,
    /// Scope of the file the recipe came from.
    pub(crate) scope: Scope,
    /// The file.
    pub(crate) file: PathBuf,
}

/// The call of `recipe` with `action: run` that is the whole program.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RunCall {
    /// Name of the recipe.
    pub(crate) name: String,
    /// Scope the call restricts the search to.
    pub(crate) scope: Option<Scope>,
    /// Values for the parameters of the program of the recipe.
    pub(crate) with: Option<Map<String, Json>>,
}

/// What a bound program holds of `recipe` with `action: run`.
#[derive(Debug, PartialEq)]
pub(crate) enum Calls {
    /// No such call.
    None,
    /// The whole program is one such call.
    Whole(RunCall),
    /// Such a call stands in a larger program.
    Misplaced,
}

/// The result of the replacement.
pub(crate) struct Expanded {
    /// The program that runs: the one given, or that of the last recipe.
    pub(crate) compiled: Compiled,
    /// The request as it applies to that program.
    pub(crate) prepared: Prepared,
}

/// Reports whether the stage is a run call.
fn is_run(stage: &BoundStage) -> bool {
    stage.name == COMMAND
        && stage.args.iter().any(|arg| {
            arg.name == "action"
                && matches!(&arg.value, BoundExpr::Enum { v } | BoundExpr::Text { v } if v == Action::Run.as_str())
        })
}

/// Number of calls of `recipe run` in a stage and in the pipelines that are
/// values of its arguments.
fn runs_in_stage(stage: &BoundStage) -> usize {
    let own = usize::from(is_run(stage));
    let nested: usize = stage.args.iter().map(|arg| runs_in_expr(&arg.value)).sum();
    own + nested
}

/// Counts the run calls in the expression.
fn runs_in_expr(expr: &BoundExpr) -> usize {
    match expr {
        BoundExpr::Sub { p } => {
            let head = match &p.head {
                BoundHead::Stage(stage) => runs_in_stage(stage),
                _ => 0,
            };
            head + p.stages.iter().map(runs_in_stage).sum::<usize>()
        }
        BoundExpr::List { items } => items.iter().map(runs_in_expr).sum(),
        BoundExpr::Map { entries } => entries.iter().map(|entry| runs_in_expr(&entry.v)).sum(),
        _ => 0,
    }
}

/// Finds the calls of `recipe run` of a bound program.
pub(crate) fn find_calls(bound: &BoundDocument) -> Result<Calls, Error> {
    let mut pipelines = Vec::new();
    nested_pipelines(&bound.program.statements, &mut pipelines);
    let total: usize = pipelines
        .iter()
        .map(|pipeline| {
            let head = match &pipeline.head {
                BoundHead::Stage(stage) => runs_in_stage(stage),
                _ => 0,
            };
            head + pipeline.stages.iter().map(runs_in_stage).sum::<usize>()
        })
        .sum();
    if total == 0 {
        return Ok(Calls::None);
    }
    let whole = match bound.program.statements.as_slice() {
        [BoundStatement::Pipeline(pipeline)] if pipeline.stages.is_empty() => {
            match &pipeline.head {
                BoundHead::Stage(stage) if is_run(stage) => Some(stage),
                _ => None,
            }
        }
        _ => None,
    };
    match (whole, total) {
        (Some(stage), 1) => run_call(stage).map(Calls::Whole),
        _ => Ok(Calls::Misplaced),
    }
}

/// Returns the argument of the stage with the name.
fn arg<'s>(stage: &'s BoundStage, name: &str) -> Option<&'s BoundArg> {
    stage.args.iter().find(|arg| arg.name == name)
}

/// Reads the run call of the stage.
fn run_call(stage: &BoundStage) -> Result<RunCall, Error> {
    let name = match arg(stage, "name").map(|arg| &arg.value) {
        Some(BoundExpr::Text { v }) => v.clone(),
        Some(BoundExpr::Null) | None => {
            return Err(Error::new(
                ErrorCode::MissingParam,
                "`recipe` with `action: run` needs a value for `name`",
            )
            .with_stage(Stage::Bind)
            .with_fix("recipe run \"<name>\""));
        }
        Some(_) => {
            return Err(invalid(
                "the name of the recipe to run is written as a text, not as an expression",
            ));
        }
    };
    let scope = match arg(stage, "scope").map(|arg| &arg.value) {
        Some(BoundExpr::Enum { v } | BoundExpr::Text { v }) => Some(
            Scope::parse(v).ok_or_else(|| invalid(format!("`{v}` is not a scope of a recipe")))?,
        ),
        _ => None,
    };
    let with = match arg(stage, "with").map(|arg| &arg.value) {
        Some(BoundExpr::Map { entries }) => {
            let mut values = Map::new();
            for entry in entries {
                values.insert(entry.k.clone(), json_of(&entry.k, &entry.v)?);
            }
            Some(values)
        }
        _ => None,
    };
    Ok(RunCall { name, scope, with })
}

/// The JSON that `bind_params` reads for a value written in `with`: numbers
/// and booleans as they are, sizes and durations as text with a unit, which
/// the declared type reads.
fn json_of(key: &str, expr: &BoundExpr) -> Result<Json, Error> {
    let not_literal = || {
        Error::new(
            ErrorCode::Type,
            format!("the value of `{key}` in `with` is written as a literal: text, number, boolean, size, duration, list or map"),
        )
        .with_stage(Stage::Bind)
    };
    Ok(match expr {
        BoundExpr::Null => Json::Null,
        BoundExpr::Bool { v } => Json::Bool(*v),
        BoundExpr::Int { v } => Json::from(*v),
        BoundExpr::Num { v } => serde_json::Number::from_f64(*v)
            .map(Json::Number)
            .ok_or_else(not_literal)?,
        BoundExpr::Text { v }
        | BoundExpr::Path { v }
        | BoundExpr::Glob { v }
        | BoundExpr::Key { v }
        | BoundExpr::Enum { v }
        | BoundExpr::Instant { v } => Json::String(v.clone()),
        BoundExpr::Size { v } => Json::String(format!("{v}b")),
        BoundExpr::Dur { v } => Json::String(format!("{v}ms")),
        BoundExpr::List { items } => Json::Array(
            items
                .iter()
                .map(|item| json_of(key, item))
                .collect::<Result<Vec<Json>, Error>>()?,
        ),
        BoundExpr::Map { entries } => Json::Object(
            entries
                .iter()
                .map(|entry| Ok((entry.k.clone(), json_of(key, &entry.v)?)))
                .collect::<Result<Map<String, Json>, Error>>()?,
        ),
        _ => return Err(not_literal()),
    })
}

/// Marks an error of the program of a recipe with the recipe it comes from:
/// the message names the recipe and its file, and the details carry the same
/// facts. The position of the error is a position in the program of the
/// recipe, which `recipe show` prints.
fn in_recipe(mut error: Error, found: &Found) -> Error {
    error.message = format!(
        "recipe `{}` ({}, {}): {}",
        found.recipe.name,
        found.scope.as_str(),
        found.file.display(),
        error.message
    );
    error
        .with_detail(
            "recipe",
            serde_json::json!({
                "name": found.recipe.name,
                "scope": found.scope.as_str(),
                "file": found.file.display().to_string(),
            }),
        )
        .with_next_step(format!("recipe show \"{}\"", found.recipe.name))
}

/// Builds the error of a recipe that calls itself.
fn cycle(trail: &[Used], found: &Found) -> Error {
    let mut chain: Vec<&str> = trail.iter().map(|used| used.name.as_str()).collect();
    chain.push(found.recipe.name.as_str());
    invalid(format!(
        "the recipe `{}` runs itself through the chain {}; a recipe cannot run a recipe that is \
         already running",
        found.recipe.name,
        chain.join(" > ")
    ))
    .with_problem("recipe_cycle")
    .with_actual(serde_json::json!(chain))
    .with_next_step(format!("recipe show \"{}\"", found.recipe.name))
}

/// Builds the error of recipes nested too deep.
fn too_deep(trail: &[Used]) -> Error {
    let chain: Vec<&str> = trail.iter().map(|used| used.name.as_str()).collect();
    invalid(format!(
        "recipes run one another more than {MAX_DEPTH} deep: {}; merge the programs into one \
         recipe",
        chain.join(" > ")
    ))
    .with_problem("recipe_depth")
    .with_actual(serde_json::json!(chain))
}

impl Engine {
    /// Locations of the recipe files for a request.
    pub(crate) fn recipe_locations(&self, prepared: &Prepared) -> Locations {
        Locations {
            account_dir: self.inner.loader.account_dir(),
            base: prepared.options.base.as_deref().map(PathBuf::from),
            config_dir: prepared.config.project().map(|project| project.dir.clone()),
        }
    }

    /// Replaces a program that is the call `recipe run` by the program of the
    /// recipe, and again while that program is such a call.
    ///
    /// # Errors
    ///
    /// `E_NOT_FOUND` for a recipe that does not exist, the binding errors of
    /// the program of the recipe marked with the recipe, `E_INVALID_VALUE` for
    /// a chain that runs itself or is deeper than [`MAX_DEPTH`], and
    /// `E_UNSUPPORTED` for a call that is not the whole program.
    pub(crate) fn expand_recipes(
        &self,
        compiled: Compiled,
        prepared: &Prepared,
    ) -> Result<Expanded, Error> {
        let mut compiled = compiled;
        let mut prepared = prepared.clone();
        let places = self.recipe_locations(&prepared);
        let mut trail: Vec<Used> = Vec::new();
        loop {
            let call = match find_calls(&compiled.bound)? {
                Calls::None => break,
                Calls::Misplaced => return Err(run_inside_program()),
                Calls::Whole(call) => call,
            };
            let found = places.find(&call.name, call.scope)?;
            if trail
                .iter()
                .any(|used| used.name == found.recipe.name && used.file == found.file)
            {
                return Err(cycle(&trail, &found));
            }
            if trail.len() >= MAX_DEPTH {
                return Err(too_deep(&trail));
            }
            prepared.params = if trail.is_empty() {
                call.with.or_else(|| prepared.params.take())
            } else {
                call.with
            };
            trail.push(Used {
                name: found.recipe.name.clone(),
                scope: found.scope,
                file: found.file.clone(),
            });
            compiled = self
                .compile(&found.recipe.program, None, &prepared)
                .map_err(|error| in_recipe(error, &found))?;
        }
        prepared.recipes = trail;
        Ok(Expanded { compiled, prepared })
    }
}

/// The header line of a response: the recipes that ran, outermost first.
pub(crate) fn header(used: &[Used]) -> Option<String> {
    let first = used.first()?;
    let mut line = format!("recipe {} ({})", first.name, first.scope.as_str());
    for next in used.iter().skip(1) {
        line.push_str(&format!(" > {} ({})", next.name, next.scope.as_str()));
    }
    Some(line)
}

/// Puts the header line below the first line of the rendered text of a
/// response, so that the first line stays the verdict. A response without
/// rendered text, the format `json`, is left as the program of the recipe made
/// it.
pub(crate) fn tag_response(response: &mut Response, used: &[Used]) {
    let (Some(line), Some(rendered)) = (header(used), response.rendered.as_mut()) else {
        return;
    };
    rendered.text = match rendered.text.split_once('\n') {
        Some((first, rest)) => format!("{first}\n{line}\n{rest}"),
        None => format!("{}\n{line}", rendered.text),
    };
}

#[cfg(test)]
#[path = "tests/expand.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
