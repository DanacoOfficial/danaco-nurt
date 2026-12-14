// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ext::stage
// Responsibility:   Commands of extensions as stage implementations.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Commands of extensions as stage implementations.
//!
//! [`ExtensionStage`] implements [`StageImpl`] for one `[[stage]]` entry of a
//! manifest on top of an [`ExtRuntime`] (a WebAssembly component or a
//! native library). A command without `writes` is a read stage: the input
//! records go to the extension and its output records come back. A command
//! with `writes` is an effect stage: during the plan step the extension runs
//! and the files it writes through the host are only recorded; the preview
//! shows them as changes, and the apply step writes them through the
//! log transaction, so the change can be undone.

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, Follow, FsErrorKind};
use nurt_contracts::log::{
    Expect, Mutation, MutationTx, TargetAction, TargetIndex, TargetPath, TargetSpec,
};
use nurt_contracts::record::{Change, ChangeAction};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, ReadStage,
    RecordStream, StageData, StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::{Record, RecordKind, Size};

use crate::error::{error, stage_failed};
use crate::manifest::{Permissions, StageEntry};
use crate::policy::{PathPolicy, PlaceholderRoots};
use crate::store::InstalledExt;
use crate::wire::{args_to_json, record_from_json, record_to_json};

/// Name of the input kind that stands for every record kind.
pub const ANY_KIND: &str = "any";

/// One call of a command of an extension.
#[derive(Debug)]
pub struct GuestCall<'a> {
    /// Full command name.
    pub command: &'a str,
    /// Arguments as one JSON object.
    pub args: String,
    /// Input records in JSON form.
    pub input: Vec<String>,
    /// Paths the extension may reach.
    pub policy: &'a PathPolicy,
    /// The command may plan file writes.
    pub writes: bool,
}

/// A file write planned by an extension, already checked against the
/// manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedWrite {
    /// Target file.
    pub path: AbsPath,
    /// New content.
    pub content: Vec<u8>,
}

/// Result of one call of a command of an extension.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuestOutput {
    /// Output records in JSON form.
    pub records: Vec<String>,
    /// Planned file writes, in the order of the calls.
    pub writes: Vec<PlannedWrite>,
}

/// Code that runs the commands of one extension.
pub trait ExtRuntime: Send + Sync {
    /// Runs one command.
    ///
    /// # Errors
    ///
    /// Fails with `E_STAGE_FAILED` when the extension reports a failure or
    /// traps, with `E_PERMISSION` when the failure follows a refused host
    /// call, and with `E_LIMIT` when the extension exceeds its resources.
    fn run(&self, call: GuestCall<'_>, ctx: &ExecCtx) -> Result<GuestOutput>;
}

/// A command of an extension registered as a stage implementation.
pub struct ExtensionStage {
    command: String,
    entry: StageEntry,
    extension: String,
    dir: PathBuf,
    permissions: Permissions,
    input: InputKinds,
    runtime: Arc<dyn ExtRuntime>,
}

impl std::fmt::Debug for ExtensionStage {
    /// Writes the debug form of the stage.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtensionStage")
            .field("command", &self.command)
            .field("input", &self.input)
            .finish_non_exhaustive()
    }
}

/// Input kinds of a stage entry.
///
/// # Errors
///
/// Fails with `E_CATALOG` for a name that is neither a record kind nor
/// [`ANY_KIND`].
pub fn input_kinds(entry: &StageEntry) -> Result<InputKinds> {
    if entry.input.is_empty() {
        return Ok(InputKinds::None);
    }
    if entry.input.iter().any(|kind| kind == ANY_KIND) {
        return Ok(InputKinds::Any);
    }
    entry
        .input
        .iter()
        .map(|kind| parse_kind(kind))
        .collect::<Result<Vec<_>>>()
        .map(InputKinds::Only)
}

/// Record kind named in a manifest.
///
/// # Errors
///
/// Fails with `E_CATALOG` for an unknown kind.
pub fn parse_kind(kind: &str) -> Result<RecordKind> {
    RecordKind::from_str(kind).map_err(|_| {
        error(
            ErrorCode::Catalog,
            format!("`{kind}` is not a record kind; use a kind of the catalog or `{ANY_KIND}`"),
        )
    })
}

struct PlannedEffect {
    writes: Vec<(PlannedWrite, TargetAction, Expect)>,
    records: Vec<Record>,
}

impl ExtensionStage {
    /// Stage implementation of `entry` of the installed extension
    /// `extension`, run by `runtime`.
    ///
    /// # Errors
    ///
    /// Fails with `E_CATALOG` for an unknown input kind.
    pub fn new(
        extension: &InstalledExt,
        entry: &StageEntry,
        runtime: Arc<dyn ExtRuntime>,
    ) -> Result<Self> {
        Ok(Self {
            command: format!("{}.{}", extension.name(), entry.name),
            entry: entry.clone(),
            extension: extension.name().to_owned(),
            dir: extension.dir.clone(),
            permissions: extension.manifest.permissions.clone(),
            input: input_kinds(entry)?,
            runtime,
        })
    }

    /// Full command name.
    #[must_use]
    pub fn command(&self) -> &str {
        &self.command
    }

    /// The irreversible effect of a call of a native function.
    fn call_irreversible(&self) -> IrreversibleEntry {
        let mut entry = IrreversibleEntry::new(Irreversible::ExternalEffect);
        entry.detail = Some(format!("call of a native function by {}", self.command));
        entry
    }

    /// Calls the guest with the arguments and returns its output.
    fn call(
        &self,
        args: &BoundArgs,
        input: StageInput<'_>,
        ctx: &ExecCtx,
    ) -> Result<(Vec<Record>, Vec<PlannedWrite>)> {
        let records = match input.data {
            StageData::None => Vec::new(),
            StageData::Records(stream) => stream.collect_bounded(ctx.limits().max_records)?,
            StageData::Value(_) => {
                return Err(error(
                    ErrorCode::Type,
                    format!("`{}` needs input records, not a single value", self.command),
                ));
            }
            _ => Vec::new(),
        };
        let policy = PathPolicy::new(
            &self.extension,
            &self.permissions,
            &PlaceholderRoots::from_ctx(ctx, &self.dir),
        );
        let call = GuestCall {
            command: &self.command,
            args: args_to_json(args, ctx)?,
            input: records.iter().map(record_to_json).collect(),
            policy: &policy,
            writes: self.entry.writes,
        };
        let output = self.runtime.run(call, ctx)?;
        let records = output
            .records
            .iter()
            .map(|text| {
                record_from_json(text).map_err(|problem| {
                    stage_failed(
                        &self.command,
                        format!("it returned an invalid record: {problem}"),
                    )
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok((records, output.writes))
    }
}

impl StageImpl for ExtensionStage {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: self.command.clone(),
            source: self.entry.source,
            input: self.input.clone(),
        }
    }

    /// Returns the stage as a read stage when it does not write.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        (!self.entry.writes && self.entry.call.is_none()).then_some(self as &dyn ReadStage)
    }

    /// Returns the stage as an effect stage when it writes.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        (self.entry.writes || self.entry.call.is_some()).then_some(self as &dyn EffectStage)
    }
}

impl ReadStage for ExtensionStage {
    /// Executes the stage with the arguments and returns its records.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let (records, writes) = self.call(args, input, ctx)?;
        if !writes.is_empty() {
            return Err(stage_failed(
                &self.command,
                "it planned file writes, but its manifest does not declare `writes = true`",
            ));
        }
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

/// The writes of one call with one write per path: when an extension writes a
/// file twice, the last content counts and the file keeps the place of its
/// first write.
fn last_write_per_path(writes: Vec<PlannedWrite>) -> Vec<PlannedWrite> {
    let mut kept: Vec<PlannedWrite> = Vec::with_capacity(writes.len());
    for write in writes {
        match kept.iter_mut().find(|known| known.path == write.path) {
            Some(known) => known.content = write.content,
            None => kept.push(write),
        }
    }
    kept
}

/// Converts the planned write into a change with its target.
fn planned_change(write: &PlannedWrite, ctx: &ExecCtx) -> Result<(Change, TargetAction, Expect)> {
    let fs = ctx.require_fs()?;
    let content_size = Size::from(u64::try_from(write.content.len()).unwrap_or(u64::MAX));
    match fs.metadata(&write.path, Follow::NoFollow) {
        Ok(meta) => {
            let mut change = Change::new(write.path.to_language_string(), ChangeAction::Modify);
            change.size_before = Some(Size::from(meta.size));
            change.size_after = Some(content_size);
            Ok((change, TargetAction::Modify, Expect::Etag(meta.etag())))
        }
        Err(problem) if problem.kind == FsErrorKind::NotFound => {
            let mut change = Change::new(write.path.to_language_string(), ChangeAction::Create);
            change.size_after = Some(content_size);
            Ok((change, TargetAction::Create, Expect::Absent))
        }
        Err(problem) => Err(Error::from(problem)),
    }
}

impl EffectStage for ExtensionStage {
    /// Plans the effect of the stage for the arguments.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        if self.entry.call.is_some() {
            let mut plan = EffectPlan::new();
            plan.irreversible.push(self.call_irreversible());
            return Ok(plan);
        }
        let (records, writes) = self.call(args, input, ctx)?;
        let mut plan = EffectPlan::new();
        let mut planned = Vec::with_capacity(writes.len());
        for write in last_write_per_path(writes) {
            let (change, action, expect) = planned_change(&write, ctx)?;
            plan.changes.push(change);
            planned.push((write, action, expect));
        }
        plan.bulk = planned.len() > 1;
        plan.preview.clone_from(&records);
        Ok(plan.with_state(PlannedEffect {
            writes: planned,
            records,
        }))
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        if self.entry.call.is_some() {
            let irreversible = self.call_irreversible();
            tx.mark_irreversible(irreversible.clone());
            let (records, _) = self.call(args, StageInput::none(), ctx)?;
            let mut outcome =
                EffectOutcome::new(StageOutput::records(RecordStream::from_records(records)));
            outcome.irreversible = vec![irreversible];
            return Ok(outcome);
        }
        let state = plan.take_state::<PlannedEffect>().ok_or_else(|| {
            error(
                ErrorCode::Internal,
                format!("the plan of `{}` lost its planned writes", self.command),
            )
        })?;
        // The grants were checked when the extension asked for the writes;
        // a path may have been replaced by a link since, so they are checked
        // again before anything is written.
        let policy = PathPolicy::new(
            &self.extension,
            &self.permissions,
            &PlaceholderRoots::from_ctx(ctx, &self.dir),
        );
        if !state.writes.is_empty() {
            let fs = ctx.require_fs()?;
            for (write, _, _) in &state.writes {
                policy.check_write(&write.path.as_path().to_string_lossy(), fs)?;
            }
        }
        let targets: Vec<TargetSpec> = state
            .writes
            .iter()
            .map(|(write, action, expect)| TargetSpec {
                path: TargetPath::Fs(write.path.clone()),
                action: action.clone(),
                expect: expect.clone(),
                size_hint: u64::try_from(write.content.len()).ok(),
            })
            .collect();
        if !targets.is_empty() {
            tx.preserve(&targets)?;
        }
        for (index, (write, _, _)) in state.writes.into_iter().enumerate() {
            let index = u32::try_from(index)
                .map_err(|_| error(ErrorCode::Limit, "too many planned writes"))?;
            tx.apply(TargetIndex(index), Mutation::WriteBytes(write.content))?;
        }
        let mut outcome = EffectOutcome::new(StageOutput::records(RecordStream::from_records(
            state.records,
        )));
        outcome.changes = std::mem::take(&mut plan.changes);
        Ok(outcome)
    }
}

#[cfg(test)]
#[path = "tests/stage.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
