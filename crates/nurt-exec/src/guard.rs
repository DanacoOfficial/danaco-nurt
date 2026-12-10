// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::guard
// Responsibility:   Pre-flight checks and conflict detection around the transaction of an effect.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Pre-flight checks and conflict detection around the transaction of an
//! effect.
//!
//! The executor hands an effect stage a [`GuardTx`] instead of the bare
//! transaction of the log. The guard does two things before the stage
//! changes anything:
//!
//! 1. It checks every target the stage declares with
//!    [`MutationTx::preserve`] and reports all problems at once (see
//!    [`crate::preflight`]), so that a caller does not learn about them one at
//!    a time.
//! 2. It replaces [`Expect::Unchecked`] of an existing file by the state the
//!    file had when the effect was planned. A file that another process
//!    changed in between is not overwritten: the call fails with `E_STALE` and
//!    names the files and the way to overwrite deliberately
//!    ([`ConflictPolicy::Force`]).
//!
//! The comparison with the planned state happens twice: in the check before
//! the first change, which reports it together with the other problems, and
//! again by the log at the moment of the change, atomically with it.

use std::collections::{HashMap, HashSet};

use nurt_contracts::error::{ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, Etag, FileKind, FileMeta, Follow, Fs, FsErrorKind, WriteHandle};
use nurt_contracts::log::{
    Applied, CONFLICT_POLICY_ENV, ConflictPolicy, ExemptWrite, Expect, ExternalChange, Mutation,
    MutationTx, OpHandle, OpId, Preserved, RollbackReason, RollbackReport, TargetAction,
    TargetIndex, TargetPath, TargetSpec, conflict_error,
};
use nurt_contracts::record::Change;
use nurt_contracts::report::IrreversibleEntry;
use nurt_contracts::stage::{ExecCtx, ExecStep};

use crate::flow::{at_step, internal};
use crate::preflight;

/// Policy of the call: the extension of the execution context when the host
/// set one, otherwise the environment variable [`CONFLICT_POLICY_ENV`], and
/// [`ConflictPolicy::Detect`] when neither is set.
pub(crate) fn policy_of(ctx: &ExecCtx) -> ConflictPolicy {
    if let Some(policy) = ctx.extensions().get::<ConflictPolicy>() {
        return *policy;
    }
    ctx.host()
        .env_var(CONFLICT_POLICY_ENV)
        .and_then(|value| value.to_str().and_then(ConflictPolicy::parse))
        .unwrap_or_default()
}

/// State of a target when the effect was planned.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Known {
    /// The entry did not exist.
    Absent,
    /// A regular file with this entity tag.
    File(Etag),
}

/// States of the targets of a plan, observed once the plan is complete.
#[derive(Debug, Default)]
pub(crate) struct KnownStates {
    states: HashMap<AbsPath, Known>,
}

impl KnownStates {
    /// Observes the paths of `changes`. Only regular files with one name and
    /// missing entries are recorded: a directory changes with every entry
    /// that is removed from it and a file with several names changes when
    /// another name is written, so for them a difference proves nothing.
    pub(crate) fn capture(ctx: &ExecCtx, changes: &[Change]) -> Self {
        let mut states = HashMap::new();
        let Some(fs) = ctx.fs() else {
            return Self { states };
        };
        let now = ctx.clock().now().unix_nanos();
        for change in changes {
            let paths = std::iter::once(change.path.as_str())
                .chain(change.from.as_ref().map(|from| from.as_str()));
            for text in paths {
                let Ok(path) = AbsPath::new(text) else {
                    continue;
                };
                if states.contains_key(&path) {
                    continue;
                }
                if let Some(known) = observe(fs, &path, now) {
                    states.insert(path, known);
                }
            }
        }
        Self { states }
    }

    /// The expectation that replaces [`Expect::Unchecked`] of `spec`.
    fn expectation(&self, spec: &TargetSpec) -> Option<Expect> {
        if spec.expect != Expect::Unchecked {
            return None;
        }
        let TargetPath::Fs(path) = &spec.path else {
            return None;
        };
        match (&spec.action, self.states.get(path)?) {
            (
                TargetAction::Modify
                | TargetAction::Replace
                | TargetAction::Delete
                | TargetAction::Truncate
                | TargetAction::Rename { .. },
                Known::File(etag),
            ) => Some(Expect::Etag(etag.clone())),
            (TargetAction::Modify, Known::Absent) => Some(Expect::Absent),
            _ => None,
        }
    }
}

/// Entity tag of a file, with the content hash when the modification time lies
/// so close to `now` that a rewrite could leave size and time unchanged.
fn observe(fs: &dyn Fs, path: &AbsPath, now_ns: i128) -> Option<Known> {
    match fs.metadata(path, Follow::NoFollow) {
        Ok(meta) if meta.kind == FileKind::File && meta.links <= 1 => {
            let mut etag = meta.etag();
            if is_racy(&meta, now_ns) {
                etag.hash = fs.content_hash(path).ok();
            }
            Some(Known::File(etag))
        }
        Ok(_) => None,
        Err(error) if error.kind == FsErrorKind::NotFound => Some(Known::Absent),
        Err(_) => None,
    }
}

/// Reports whether the file changed so recently that its metadata cannot be trusted.
fn is_racy(meta: &FileMeta, now_ns: i128) -> bool {
    let window = i128::try_from(nurt_contracts::fs::RACY_WINDOW.as_nanos()).unwrap_or(i128::MAX);
    i128::from(meta.modified_ns) >= now_ns.saturating_sub(window)
}

/// The transaction of an effect with the checks of the executor in front of
/// it.
pub(crate) struct GuardTx<'t> {
    inner: &'t mut dyn MutationTx,
    ctx: &'t ExecCtx,
    policy: ConflictPolicy,
    known: KnownStates,
    /// Targets whose expectation the guard filled in, with their text form.
    guarded: HashMap<TargetIndex, String>,
    /// Path of every declared file system target.
    paths: HashMap<TargetIndex, AbsPath>,
    /// Paths changed so far; their planned state no longer holds.
    changed: HashSet<AbsPath>,
}

impl<'t> GuardTx<'t> {
    /// Guards `inner` for an effect that planned `changes`.
    pub(crate) fn new(inner: &'t mut dyn MutationTx, ctx: &'t ExecCtx, changes: &[Change]) -> Self {
        let policy = policy_of(ctx);
        let known = if policy.is_force() {
            KnownStates::default()
        } else {
            KnownStates::capture(ctx, changes)
        };
        Self {
            inner,
            ctx,
            policy,
            known,
            guarded: HashMap::new(),
            paths: HashMap::new(),
            changed: HashSet::new(),
        }
    }

    /// Fills in the expectation of every target that has none and was seen
    /// when the effect was planned; returns the positions it changed.
    fn fill_in(&self, specs: &mut [TargetSpec]) -> Vec<usize> {
        if self.policy.is_force() {
            return Vec::new();
        }
        let mut filled = Vec::new();
        for (position, spec) in specs.iter_mut().enumerate() {
            let untouched = match &spec.path {
                TargetPath::Fs(path) => !self.changed.contains(path),
                TargetPath::Provider(_) => false,
            };
            if !untouched {
                continue;
            }
            if let Some(expect) = self.known.expectation(spec) {
                spec.expect = expect;
                filled.push(position);
            }
        }
        filled
    }

    /// Remembers the metadata of the preserved targets.
    fn remember(&mut self, specs: &[TargetSpec], preserved: &[Preserved], filled: &[usize]) {
        for (position, (spec, preserved)) in specs.iter().zip(preserved).enumerate() {
            let TargetPath::Fs(path) = &spec.path else {
                continue;
            };
            self.paths.insert(preserved.index, path.clone());
            if filled.contains(&position) {
                self.guarded
                    .insert(preserved.index, path.to_language_string());
            }
        }
    }
}

impl MutationTx for GuardTx<'_> {
    /// Returns the identifier of the operation of the inner transaction.
    fn op(&self) -> Option<OpId> {
        self.inner.op()
    }

    /// Allows the incremental mode in the inner transaction.
    fn allow_incremental(&mut self) {
        self.inner.allow_incremental();
    }

    /// Sets a savepoint in the inner transaction.
    fn savepoint(&mut self) {
        self.inner.savepoint();
    }

    /// Releases the last savepoint of the inner transaction.
    fn release_savepoint(&mut self) {
        self.inner.release_savepoint();
    }

    /// Rolls the inner transaction back to the last savepoint.
    fn rollback_to_savepoint(&mut self) -> Result<()> {
        self.inner.rollback_to_savepoint()
    }

    /// Preserves the targets and remembers their metadata.
    fn preserve(&mut self, targets: &[TargetSpec]) -> Result<Vec<Preserved>> {
        let mut specs = targets.to_vec();
        let filled = self.fill_in(&mut specs);
        if let Some(fs) = self.ctx.fs() {
            let style = self.ctx.host().info().path_style;
            let findings = preflight::check(fs, style, &specs);
            if !findings.is_empty() {
                return Err(at_step(preflight::into_error(&findings), ExecStep::Apply));
            }
        }
        let preserved = self.inner.preserve(&specs)?;
        self.remember(&specs, &preserved, &filled);
        Ok(preserved)
    }

    /// Stages the target in the inner transaction.
    fn stage(&mut self, target: TargetIndex) -> Result<Box<dyn WriteHandle>> {
        self.inner.stage(target)
    }

    /// Applies the mutation after checking that the target did not change.
    fn apply(&mut self, target: TargetIndex, mutation: Mutation) -> Result<Applied> {
        match self.inner.apply(target, mutation) {
            Ok(applied) => {
                if let Some(path) = self.paths.get(&target) {
                    self.changed.insert(path.clone());
                }
                Ok(applied)
            }
            Err(error) if error.code() == ErrorCode::Stale => match self.guarded.get(&target) {
                Some(path) => Err(at_step(
                    conflict_error(std::slice::from_ref(path)).with_cause(error),
                    ExecStep::Apply,
                )),
                None => Err(error),
            },
            Err(error) => Err(error),
        }
    }

    /// Records the external changes in the inner transaction.
    fn observe_external(&mut self, changes: &[ExternalChange]) -> Result<Vec<Applied>> {
        self.inner.observe_external(changes)
    }

    /// Marks the entry as irreversible in the inner transaction.
    fn mark_irreversible(&mut self, marker: IrreversibleEntry) {
        self.inner.mark_irreversible(marker);
    }

    /// Records the exempt write in the inner transaction.
    fn record_exempt(&mut self, write: ExemptWrite) {
        self.inner.record_exempt(write);
    }

    /// Reports an error, because the guard must be finished through its owner.
    fn commit(self: Box<Self>) -> Result<OpHandle> {
        Err(at_step(
            internal("a stage must not commit the operation"),
            ExecStep::Apply,
        ))
    }

    /// Reports an error, because the guard must be finished through its owner.
    fn rollback(self: Box<Self>, _reason: RollbackReason) -> Result<RollbackReport> {
        Err(at_step(
            internal("a stage must not roll back the operation"),
            ExecStep::Apply,
        ))
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
