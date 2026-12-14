// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::insert
// Responsibility:   The `insert` command: insertion of lines before or after lines and matches, or at the start or end of files.
// Dependencies:     nurt_contracts, nurt_testkit, nurt_text
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `insert` command: insertion of lines before or after lines and
//! matches, or at the start or end of files.
//!
//! | Form | Input | Place |
//! |---|---|---|
//! | source | none | `line` of the file `in` with `position`; without `line`, the start (`before`, `start`) or the end (`after`, `end`) of the file |
//! | stage | `line`, `match` | the line of every record with `position`; `start` and `end` once per file |
//! | stage | `entry` | the start (`before`, `start`) or the end (`after`, `end`) of every file |
//!
//! All insertions into one file are planned against the file as read, so
//! the line numbers of the input do not move because of earlier insertions.
//! The inserted text takes the line endings of the file. Text inserted at
//! the end of a file without a final line break does not add one unless
//! `ensure_newline` is set. A line outside the file fails with
//! `E_OUT_OF_RANGE` before anything is written.

use std::collections::HashMap;
use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::MutationTx;
use nurt_contracts::record;
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StaticInfo,
};
use nurt_contracts::value::{RecordKind, Value};
use nurt_text::edit_plan::{self, EditOptions, InsertChange, Position};

use super::edit::{
    FileEdit, LINE, apply_edits, check_record_etag, edit_error, effect_plan, missing_param,
    position_param, read_checked, type_error,
};
use super::validate;
use crate::common::params;
use crate::common::path::{path_list_arg_for_change, record_path};

const COMMAND: &str = "insert";
const TEXT: &str = "text";
const IN: &str = "in";
const ENSURE_NEWLINE: &str = "ensure_newline";

/// The `insert` command.
pub(crate) struct Insert;

/// Stage implementations of this module.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Insert)]
}

impl StageImpl for Insert {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::Only(vec![RecordKind::Line, RecordKind::Match, RecordKind::Entry]),
        }
    }

    /// Checks the arguments of the stage and returns its static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        text_param(args)?;
        position_param(args)?;
        let mut info = StaticInfo::default();
        match args.value(IN) {
            Some(Value::List(items)) => info
                .paths
                .extend(items.iter().filter_map(Value::as_str).map(str::to_owned)),
            Some(value) => info.paths.extend(value.as_str().map(str::to_owned)),
            None => {}
        }
        Ok(info)
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Insert {
    /// Plans the effect of the stage.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let text = text_param(args)?;
        let position = position_param(args)?;
        let options = EditOptions {
            ensure_newline: args.bool(ENSURE_NEWLINE)?.unwrap_or(false),
            ..EditOptions::default()
        };
        let validate = validate::validate_param(args)?;
        let if_match = params::if_match_param(args, ctx)?;
        let targets = if input.is_none() {
            source_targets(args, ctx, position)?
        } else {
            record_targets(input.into_records()?, ctx, position)?
        };

        let mut edits = Vec::with_capacity(targets.len());
        for target in targets {
            ctx.checkpoint()?;
            let file = read_checked(ctx, &target.path, if_match.as_ref())?;
            if let Some(etag) = &target.etag {
                check_record_etag(&file, etag)?;
            }
            let changes: Vec<edit_plan::Change> = target
                .places
                .iter()
                .map(|(line, position)| {
                    edit_plan::Change::Insert(InsertChange {
                        text: text.to_owned(),
                        line: *line,
                        position: *position,
                    })
                })
                .collect();
            let planned = edit_plan::plan(&file.text, &changes, &options)
                .map_err(|error| edit_error(&error, &target.path))?;
            edits.push(FileEdit {
                file,
                text: planned.text,
                replacements: None,
            });
        }
        let notable = if edits.is_empty() {
            vec![NotableEntry::new(Notable::NothingMatched)]
        } else {
            Vec::new()
        };
        effect_plan(ctx, COMMAND, validate, edits, notable)
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        apply_edits(plan, tx, ctx)
    }
}

/// Returns the text argument, or an error when it is not text.
fn text_param(args: &BoundArgs) -> Result<&str> {
    match args.require(TEXT)? {
        Value::Text(text) => Ok(text),
        _ => Err(type_error(COMMAND, TEXT, "a text")),
    }
}

/// Insertion into one file: the places, each a line and a position, and the
/// entity tag of the input records.
#[derive(Debug)]
struct Target {
    path: AbsPath,
    etag: Option<String>,
    places: Vec<(Option<i64>, Position)>,
}

impl Target {
    /// Adds the place to the list when it is not there yet.
    fn add(&mut self, place: (Option<i64>, Position)) {
        if !self.places.contains(&place) {
            self.places.push(place);
        }
    }
}

/// Position at the start or end of a file for a place without a line.
fn file_position(position: Position) -> Position {
    match position {
        Position::Before | Position::Start => Position::Start,
        Position::After | Position::End => Position::End,
    }
}

/// Files of the source form: the paths of `in`, a single path or a list, each
/// once, with the same place in every file.
fn source_targets(args: &BoundArgs, ctx: &ExecCtx, position: Position) -> Result<Vec<Target>> {
    let paths = path_list_arg_for_change(args, IN, ctx)?;
    if paths.is_empty() {
        return Err(missing_param(COMMAND, IN));
    }
    let line = args.int(LINE)?;
    let place = match (line, position) {
        (Some(line), Position::Before | Position::After) => (Some(line), position),
        _ => (None, file_position(position)),
    };
    let mut seen = std::collections::HashSet::new();
    Ok(paths
        .into_iter()
        .filter(|path| seen.insert(path.clone()))
        .map(|path| Target {
            path,
            etag: None,
            places: vec![place],
        })
        .collect())
}

/// Files of the stage form in the order of their first record, each with
/// its places in the order of the records.
fn record_targets(
    stream: RecordStream<'_>,
    ctx: &ExecCtx,
    position: Position,
) -> Result<Vec<Target>> {
    let mut targets: Vec<Target> = Vec::new();
    let mut index: HashMap<AbsPath, usize> = HashMap::new();
    for item in stream {
        let record = item?;
        ctx.checkpoint()?;
        let path = record_path(&record, ctx)?;
        let (line, etag) = match record.kind {
            RecordKind::Line => {
                let line = record::Line::try_from(record)?;
                (Some(line.no), line.etag)
            }
            RecordKind::Match => {
                let found = record::Match::try_from(record)?;
                (Some(found.no), found.etag)
            }
            RecordKind::Entry => (None, String::new()),
            other => {
                return Err(Error::new(
                    ErrorCode::Type,
                    format!(
                        "`{COMMAND}` does not accept `{other}` records: pass `line`, `match` or `entry` records"
                    ),
                ));
            }
        };
        let place = match (line, position) {
            (Some(line), Position::Before | Position::After) => {
                (Some(i64::try_from(line).unwrap_or(i64::MAX)), position)
            }
            _ => (None, file_position(position)),
        };
        let slot = *index.entry(path.clone()).or_insert_with(|| {
            targets.push(Target {
                path,
                etag: None,
                places: Vec::new(),
            });
            targets.len() - 1
        });
        let Some(target) = targets.get_mut(slot) else {
            continue;
        };
        if !etag.is_empty() {
            target.etag.get_or_insert(etag);
        }
        target.add(place);
    }
    Ok(targets)
}

#[cfg(test)]
#[path = "tests/insert.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
