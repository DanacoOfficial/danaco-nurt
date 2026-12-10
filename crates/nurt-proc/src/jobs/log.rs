// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::jobs::log
// Responsibility:   Log transaction of a run.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Log transaction of a run.
//!
//! A run keeps its transaction open from the preparation of change detection
//! until the program has ended and its changes are recorded. Without a
//! log store the run proceeds with a transaction that keeps nothing and
//! marks every change irreversible.

use std::fs;

use nurt_contracts::bound::{
    BoundArg, BoundDocument, BoundExpr, BoundHead, BoundPipeline, BoundProgram, BoundStage,
    BoundStatement, Phase,
};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{FileKind, WriteHandle};
use nurt_contracts::log::{
    AfterState, Applied, BeforeState, BeginRequest, ExemptWrite, ExternalChange,
    ExternalChangeKind, InactiveReason, Mutation, MutationTx, OpHandle, OpId, OpKind, PreserveMode,
    Preserved, RollbackReason, RollbackReport, SessionId, TargetIndex, TargetSpec,
};
use nurt_contracts::kinds::EffectKind;
use nurt_contracts::report::IrreversibleEntry;
use nurt_contracts::stage::ExecCtx;

use crate::iface::RunRequest;

/// Why a run without a log store keeps nothing: the log is
/// unavailable as on a volume whose space service is not running.
const NO_STORE: InactiveReason = InactiveReason::ServiceDown;

/// Bound program recorded in the log entry of a run: the program given
/// by the executor in the context extensions, or a program of the single
/// command `command_name` with the command line of the run.
pub(crate) fn bound_program(
    ctx: &ExecCtx,
    command_name: &str,
    request: &RunRequest,
) -> BoundDocument {
    if let Some(document) = ctx.extensions().get::<BoundDocument>() {
        return BoundDocument::clone(&document);
    }
    let command = BoundExpr::List {
        items: request
            .command
            .iter()
            .map(|word| BoundExpr::Text { v: word.clone() })
            .collect(),
    };
    let stage = BoundStage {
        name: command_name.to_owned(),
        effect: EffectKind::Process,
        phase: Phase::Run,
        waits: true,
        args: vec![BoundArg::given("command", command)],
        span: None,
    };
    let pipeline = BoundPipeline {
        head: BoundHead::Stage(stage),
        stages: Vec::new(),
        span: None,
    };
    BoundDocument::new(
        String::new(),
        String::new(),
        BoundProgram {
            statements: vec![BoundStatement::Pipeline(pipeline)],
        },
    )
}

/// Opens the transaction of a run: a log transaction when the context
/// has a log store, otherwise a transaction that keeps nothing.
pub(crate) fn begin<'a>(
    ctx: &'a ExecCtx,
    command_name: &str,
    program: BoundDocument,
    request: &RunRequest,
) -> Box<dyn MutationTx + 'a> {
    let kind = OpKind::command(command_name);
    match ctx.log() {
        Some(store) => store.begin(BeginRequest {
            kind,
            session: request.session.clone().map(SessionId),
            program,
            corrections: Vec::new(),
            bulk: false,
            counts_as_step: true,
            preserve_budget: Some(ctx.config().run.preimage_budget.as_std()),
        }),
        None => Box::new(Unlogged::new(kind)),
    }
}

/// Transaction used without a log store: nothing is kept, every
/// declared target and every observed change of an existing entry is
/// irreversible, and no entry is written. A created entry had no previous
/// content to lose.
pub(crate) struct Unlogged {
    kind: OpKind,
    targets: u32,
    irreversible: Vec<IrreversibleEntry>,
}

impl Unlogged {
    /// Creates an empty transaction of `kind`.
    pub(crate) fn new(kind: OpKind) -> Self {
        Self {
            kind,
            targets: 0,
            irreversible: Vec::new(),
        }
    }

    /// Records the path whose previous content is not kept.
    fn not_kept(&mut self, path: String) {
        self.irreversible.push(IrreversibleEntry {
            path: Some(path),
            ..IrreversibleEntry::new(NO_STORE.irreversible())
        });
    }
}

impl MutationTx for Unlogged {
    /// Returns none because the transaction has no identifier.
    fn op(&self) -> Option<OpId> {
        None
    }

    /// Reports the targets as preserved without copying them.
    fn preserve(&mut self, targets: &[TargetSpec]) -> Result<Vec<Preserved>> {
        let mut preserved = Vec::with_capacity(targets.len());
        for _ in targets {
            preserved.push(Preserved {
                index: TargetIndex(self.targets),
                volume: None,
                mode: PreserveMode::None,
                bytes_held: 0,
                before: BeforeState::default(),
                irreversible: Some(NO_STORE.irreversible()),
                notable: Vec::new(),
            });
            self.targets = self.targets.saturating_add(1);
        }
        Ok(preserved)
    }

    /// Rejects staging because a run does not write directly.
    fn stage(&mut self, _target: TargetIndex) -> Result<Box<dyn WriteHandle>> {
        Err(direct_writes())
    }

    /// Rejects the mutation because a run does not write directly.
    fn apply(&mut self, _target: TargetIndex, _mutation: Mutation) -> Result<Applied> {
        Err(direct_writes())
    }

    /// Records the external changes observed during the run.
    fn observe_external(&mut self, changes: &[ExternalChange]) -> Result<Vec<Applied>> {
        let mut applied = Vec::with_capacity(changes.len());
        for change in changes {
            let after = after_state(change);
            // A created entry had no previous content to lose.
            if change.kind != ExternalChangeKind::Created {
                self.not_kept(change.path.as_path().to_string_lossy().into_owned());
            }
            let index = change.declared.unwrap_or_else(|| {
                let index = TargetIndex(self.targets);
                self.targets = self.targets.saturating_add(1);
                index
            });
            applied.push(Applied { index, after });
        }
        Ok(applied)
    }

    /// Adds the marker of an irreversible change.
    fn mark_irreversible(&mut self, marker: IrreversibleEntry) {
        self.irreversible.push(marker);
    }

    fn record_exempt(&mut self, _write: ExemptWrite) {}

    /// Commits the transaction and returns the handle of the operation.
    fn commit(self: Box<Self>) -> Result<OpHandle> {
        Ok(OpHandle {
            op: None,
            kind: self.kind,
            bulk: false,
            targets: Vec::new(),
            irreversible: self.irreversible,
            notable: Vec::new(),
            exempt: Vec::new(),
        })
    }

    /// Rolls the transaction back and returns the report.
    fn rollback(self: Box<Self>, _reason: RollbackReason) -> Result<RollbackReport> {
        Ok(RollbackReport {
            op: None,
            restored: Vec::new(),
            failed: Vec::new(),
        })
    }
}

/// Returns the state after the external change.
fn after_state(change: &ExternalChange) -> AfterState {
    if change.kind == ExternalChangeKind::Deleted {
        return AfterState::default();
    }
    match fs::symlink_metadata(change.path.as_path()) {
        Ok(metadata) => {
            let file_type = metadata.file_type();
            let kind = if file_type.is_file() {
                FileKind::File
            } else if file_type.is_dir() {
                FileKind::Directory
            } else if file_type.is_symlink() {
                FileKind::Symlink
            } else {
                FileKind::Special
            };
            AfterState {
                exists: true,
                kind: Some(kind),
                size: Some(metadata.len()),
                hash: None,
                mode: None,
                meta: None,
            }
        }
        Err(_) => AfterState::default(),
    }
}

/// Builds the error for direct writes during a run.
fn direct_writes() -> Error {
    Error::new(
        ErrorCode::StageFailed,
        "a run records the changes of its program only; direct writes need an operation store",
    )
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
