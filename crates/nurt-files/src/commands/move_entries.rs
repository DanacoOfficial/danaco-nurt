// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::move_entries
// Responsibility:   `move`: moves files, links and directory trees.
// Dependencies:     nurt_contracts, nurt_testkit, serde_json
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `move`: moves files, links and directory trees.
//!
//! Every moved entry is one target of the transaction, declared as a rename
//! to its destination. The log renames within a volume and copies and
//! deletes between volumes; the plan reports the latter as `cross_device`.
//! A directory tree is moved as a whole.

use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, FileKind, FileMeta, Follow, Fs};
use nurt_contracts::log::{Expect, FileOp, MutationTx};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, StageDescriptor,
    StageImpl, StageInput,
};
use nurt_contracts::value::{RecordKind, Size};
use serde_json::Value as Json;

use super::conflict::{
    Destination, Occupant, OnConflict, Placer, Source, Step, TO, destination,
    directory_exists_error, effect_output, exists_error, into_itself_error, is_case_variant,
    kind_mismatch_error, lies_inside, missing_state, on_conflict_param, require_shared_directory,
    run_steps, same_entry_error, sources, walk_tree,
};
use crate::common::access::ensure_parents_writable;
use crate::common::mutation::planned_change;
use crate::common::path::PATH_FIELD;
use crate::common::protect;
use crate::registry;

const COMMAND: &str = "move";
const FROM: &str = "from";

/// Stage of `move`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Move;

/// Stages of this module.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Move)]
}

impl StageImpl for Move {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::Only(vec![RecordKind::Entry]),
        }
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

/// Counters of the `effect` record.
#[derive(Debug, Clone, Copy, Default)]
struct Summary {
    moved: u64,
    overwritten: u64,
    skipped: u64,
    cross_device: u64,
}

impl Summary {
    fn pairs(self) -> [(&'static str, u64); 4] {
        [
            ("moved", self.moved),
            ("overwritten", self.overwritten),
            ("skipped", self.skipped),
            ("cross_device", self.cross_device),
        ]
    }
}

/// Private state of the plan.
#[derive(Debug)]
struct MoveState {
    steps: Vec<Step>,
    summary: Summary,
}

impl EffectStage for Move {
    /// Plans the effect of the stage.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let fs = ctx.require_fs()?;
        let on_conflict = on_conflict_param(args, OnConflict::Error)?;
        let input = match registry::route(args, input, FROM)? {
            registry::Route::Registry(registered, destination) => {
                return plan_registry(ctx, &registered, &destination);
            }
            registry::Route::Files(input) => input,
        };
        let sources = sources(args, input, ctx, FROM)?;
        reject_nested(&sources)?;
        let shared = sources.len() > 1 && args.expr(TO).is_none();
        let mut planner = Planner {
            fs,
            ctx,
            on_conflict,
            placer: Placer::new(fs),
            steps: Vec::new(),
            touched: Vec::new(),
            summary: Summary::default(),
        };
        for (index, source) in sources.iter().enumerate() {
            if index % super::conflict::CHECKPOINT_INTERVAL == 0 {
                ctx.checkpoint()?;
            }
            let destination = destination(args, source.record.as_ref(), ctx)?;
            if shared {
                require_shared_directory(&planner.placer, &destination, COMMAND)?;
            }
            planner.move_entry(source, &destination)?;
        }
        ensure_parents_writable(fs, planner.touched.iter())?;
        Ok(planner.finish())
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let fs = ctx.require_fs()?;
        let state = plan
            .take_state::<MoveState>()
            .ok_or_else(|| missing_state(COMMAND))?;
        let changes = run_steps(tx, state.steps, fs)?;
        let output = effect_output(COMMAND, tx, &changes, &plan.notable, &state.summary.pairs());
        let mut outcome = EffectOutcome::new(output);
        outcome.changes = changes;
        Ok(outcome)
    }
}

/// Plan of a move between registry paths: a copy and the removal of the
/// source in one transaction. The destination must not exist, so
/// `on_conflict` does not apply.
fn plan_registry(
    ctx: &ExecCtx,
    sources: &[String],
    destination: &registry::Destination,
) -> Result<EffectPlan> {
    let transfers = registry::plan_transfers(ctx, sources, destination, true)?;
    let summary = Summary {
        moved: transfers.keys + transfers.values,
        ..Summary::default()
    };
    let changes = transfers.steps.iter().map(Step::change).collect();
    let bulk = transfers.steps.len() > 1;
    let mut plan = EffectPlan::new().with_state(MoveState {
        steps: transfers.steps,
        summary,
    });
    plan.changes = changes;
    plan.bulk = bulk;
    Ok(plan)
}

/// Rejects a source that lies inside another source, which would no longer
/// exist where it was read once the enclosing directory is moved.
fn reject_nested(sources: &[Source]) -> Result<()> {
    let mut paths: Vec<&AbsPath> = sources.iter().map(|source| &source.path).collect();
    paths.sort();
    for pair in paths.windows(2) {
        if let [outer, inner] = pair
            && inner.starts_with(outer)
            && inner != outer
        {
            return Err(Error::new(
                ErrorCode::InvalidValue,
                format!(
                    "`{inner}` lies inside `{outer}`, which is moved as well: move only `{outer}`"
                ),
            )
            .with_detail(PATH_FIELD, Json::from(inner.to_language_string())));
        }
    }
    Ok(())
}

struct Planner<'a> {
    fs: &'a dyn Fs,
    ctx: &'a ExecCtx,
    on_conflict: OnConflict,
    placer: Placer<'a>,
    steps: Vec<Step>,
    /// Sources and targets of the planned renames: the directories that hold
    /// them are changed.
    touched: Vec<AbsPath>,
    summary: Summary,
}

impl Planner<'_> {
    /// Plans the move of `source` to `destination`: checks the protection of both ends, refuses a move into itself, decides about an entry already at the target and adds the rename step with the size that the check of the free space needs.
    ///
    /// # Errors
    ///
    /// Returns an error when the source or the target is protected or missing, the move is onto itself or into itself, or the conflict policy refuses the replacement.
    fn move_entry(&mut self, source: &Source, destination: &Destination) -> Result<()> {
        protect::check(self.ctx, &source.path)?;
        let meta = source.require(self.fs)?;
        let target = self.placer.place(&source.path, destination)?.path;
        protect::check_target(self.ctx, &target)?;
        if target == source.path {
            return Err(same_entry_error(&source.path));
        }
        if meta.kind == FileKind::Directory && lies_inside(self.fs, &source.path, &target) {
            return Err(into_itself_error(&source.path, &target));
        }
        self.placer.claim(&target, &source.path)?;
        let Some(replace) = self.conflict_replaces(source, &meta, &target)? else {
            return Ok(());
        };
        let crossing = !self.fs.same_volume(&source.path, &target)?;
        if crossing {
            self.summary.cross_device += 1;
            self.placer.note(
                Notable::CrossDevice,
                &source.path,
                Some(target.to_language_string()),
            );
        }
        self.touched.push(source.path.clone());
        self.touched.push(target.clone());
        let op = FileOp::rename(source.path.clone(), target, replace)
            .expecting(Expect::Etag(meta.etag()))
            .size_hint(meta.size);
        let mut step = Step::op(op);
        // A move to another volume writes the content there: the size is
        // declared for the check of the free space. A move that replaces an
        // entry declares none, because the space of the replaced entry is
        // freed and its size is not part of the plan.
        if crossing
            && !replace
            && let Some(bytes) = self.content_bytes(&source.path, &meta)?
        {
            let mut detail = planned_change(&step.target);
            detail.size_after = Some(Size::from_bytes(bytes));
            step = step.with_detail(detail);
        }
        self.steps.push(step);
        self.summary.moved += 1;
        Ok(())
    }

    /// Decides what an entry already at the `target` means for the move of `source`: `Some(false)` when the target is free, `Some(true)` when the move replaces an entry, `None` when the move is skipped.
    ///
    /// # Errors
    ///
    /// Returns an error when the target holds a directory or an entry of another kind, the same entry, or an entry that the conflict policy does not allow to replace.
    fn conflict_replaces(
        &mut self,
        source: &Source,
        meta: &FileMeta,
        target: &AbsPath,
    ) -> Result<Option<bool>> {
        let replace = match self.placer.occupant(meta, target)? {
            Occupant::Free => false,
            Occupant::Same(_) if is_case_variant(&source.path, target) => false,
            // Renaming onto another hard link of the same file removes
            // nothing, so the source would stay while the plan reports it
            // moved.
            Occupant::Same(_) => match self.on_conflict {
                OnConflict::Skip => {
                    self.summary.skipped += 1;
                    return Ok(None);
                }
                OnConflict::Overwrite | OnConflict::Error => {
                    return Err(same_entry_error(&source.path));
                }
            },
            Occupant::Directory(_) => return Err(directory_exists_error(target)),
            Occupant::Other(_) if meta.kind == FileKind::Directory => {
                return Err(kind_mismatch_error(target));
            }
            Occupant::Other(existing) => match self.on_conflict {
                OnConflict::Overwrite => {
                    self.summary.overwritten += 1;
                    self.placer.note(
                        Notable::OverwroteExisting,
                        target,
                        Some(format!("replaced {} bytes", existing.size)),
                    );
                    true
                }
                OnConflict::Skip => {
                    self.summary.skipped += 1;
                    return Ok(None);
                }
                OnConflict::Error => return Err(exists_error(target)),
            },
        };
        Ok(Some(replace))
    }

    /// Bytes of content that a file or a directory tree holds: the size of a
    /// file, the sizes of the files below a directory; `None` for a link or
    /// another entry without content.
    fn content_bytes(&self, path: &AbsPath, meta: &FileMeta) -> Result<Option<u64>> {
        match meta.kind {
            FileKind::File => Ok(Some(meta.size)),
            FileKind::Directory => {
                let mut bytes = 0_u64;
                for entry in walk_tree(self.fs, self.ctx, path)? {
                    let meta = match entry.meta {
                        Some(meta) => meta,
                        None => self.fs.metadata(&entry.path, Follow::NoFollow)?,
                    };
                    if meta.kind == FileKind::File {
                        bytes = bytes.saturating_add(meta.size);
                    }
                }
                Ok(Some(bytes))
            }
            _ => Ok(None),
        }
    }

    /// Finishes the planning and returns the effect plan.
    fn finish(self) -> EffectPlan {
        let (mut steps, mut notable) = self.placer.finish();
        steps.extend(self.steps);
        if steps.is_empty() {
            notable.push(if self.summary.skipped == 0 {
                NotableEntry::new(Notable::NothingMatched)
            } else {
                super::conflict::all_skipped(self.summary.skipped)
            });
        }
        let changes = steps.iter().map(Step::change).collect();
        let bulk = steps.len() > 1;
        let mut plan = EffectPlan::new().with_state(MoveState {
            steps,
            summary: self.summary,
        });
        plan.changes = changes;
        plan.notable = notable;
        plan.bulk = bulk;
        plan
    }
}

#[cfg(test)]
#[path = "tests/move_entries.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
