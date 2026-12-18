// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::undo::restore_context
// Responsibility:   Restoration of the targets of an undo through the log context: the steps that bring each item back
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

mod vacate;

/// Undo services of the log store: restoring transactions are linked
/// transactions of the store, and source updates write the state and item
/// state files of every part of the source entry.
impl UndoBackend for LogCtx {
    /// Begins the restore transaction for the plan.
    fn begin_restore<'a>(&'a self, plan: &'a RestorePlan) -> Box<dyn RestoreTx + 'a> {
        Box::new(CtxRestore {
            ctx: self,
            plan,
            tx: None,
            steps: Vec::new(),
            spans: Vec::new(),
            batches: Vec::new(),
            preserved: Vec::new(),
            failed: false,
        })
    }

    /// Marks the items of the operation as undone by the other operation.
    fn mark_items_undone(&self, op: OpId, items: &[TargetIndex], by: OpId) -> Result<()> {
        let fs = self.fs.as_ref();
        let scope = store::scope(op, ScopePurpose::Maintenance);
        let (parts, _) = stored_parts(self, op)?;
        for part in parts {
            let mut states = part.items;
            let mut changed = false;
            let targets: HashSet<TargetIndex> = part
                .manifest
                .targets
                .iter()
                .map(|record| record.index)
                .collect();
            let mut positions: HashMap<TargetIndex, usize> =
                HashMap::with_capacity(states.items.len());
            for (position, state) in states.items.iter().enumerate() {
                positions.entry(state.index).or_insert(position);
            }
            for &index in items.iter().filter(|index| targets.contains(index)) {
                match positions.get(&index).copied() {
                    Some(position) => {
                        if let Some(state) = states.items.get_mut(position)
                            && state.undone_by != Some(by)
                        {
                            state.undone_by = Some(by);
                            changed = true;
                        }
                    }
                    None => {
                        positions.insert(index, states.items.len());
                        states.items.push(ItemState {
                            index,
                            released: false,
                            undone_by: Some(by),
                        });
                        changed = true;
                    }
                }
            }
            if changed {
                states.items.sort_by_key(|state| state.index);
                manifest::write_items(
                    fs,
                    &scope,
                    &part.entry.tmp()?,
                    &part.entry.items()?,
                    &states,
                )?;
            }
        }
        Ok(())
    }

    /// Sets the state of the entry and the optional cause of the undo.
    fn set_state(&self, op: OpId, state: EntryState, cause: Option<UndoneCause>) -> Result<()> {
        let fs = self.fs.as_ref();
        let scope = store::scope(op, ScopePurpose::Maintenance);
        let record = match (state, cause) {
            (EntryState::Undone, Some(cause)) => StateRecord::undone_after_commit(cause),
            _ => StateRecord::new(state),
        };
        let (parts, _) = stored_parts(self, op)?;
        for part in parts.iter().filter(|part| part.state != record) {
            manifest::write_state(fs, &scope, &part.entry.tmp()?, &part.entry.state()?, record)?;
        }
        Ok(())
    }

    /// Returns the fail points of the context.
    fn failpoints(&self) -> &dyn Failpoints {
        self.failpoints.as_ref()
    }

    /// Returns whether the undo counts as an operation.
    fn count_undo_as_op(&self) -> bool {
        COUNT_UNDO_AS_OP
    }
}

/// Restoring transaction on the log store: a linked transaction whose
/// targets are the current addresses of the items, changed by the mutations
/// that bring back the recorded previous state. Its current state is
/// preserved like that of any operation, so the undo can itself be undone.
pub(super) struct CtxRestore<'a> {
    ctx: &'a LogCtx,
    plan: &'a RestorePlan,
    tx: Option<Box<dyn MutationTx + 'a>>,
    steps: Vec<Step>,
    /// Range of `steps` that restores each plan item.
    spans: Vec<std::ops::Range<usize>>,
    /// End of each batch of `steps` that is declared at once.
    batches: Vec<usize>,
    /// Facts of the declared steps, in the order of `steps`.
    preserved: Vec<Preserved>,
    /// A call failed and the log already rolled the transaction back.
    failed: bool,
}

/// Declaration and mutation that restore one item.
pub(super) struct Step {
    spec: TargetSpec,
    mutation: Mutation,
    /// Preserved directory whose entries are copied into the directory the
    /// mutation recreates.
    tree: Option<AbsPath>,
    /// Metadata recorded with the state the step brings back.
    meta: RecordedMeta,
}

/// Builds the error that reports an undeclared target.
pub(super) fn undeclared() -> Error {
    Error::new(
        ErrorCode::Internal,
        "the undo transaction was used out of order",
    )
}

impl<'a> RestoreTx for CtxRestore<'a> {
    /// Preserves the sources that the restore needs.
    fn preserve(&mut self) -> Result<()> {
        let mut sources: HashMap<OpId, Vec<StoredPart>> = HashMap::new();
        for item in &self.plan.items {
            if let std::collections::hash_map::Entry::Vacant(slot) = sources.entry(item.source.op) {
                slot.insert(stored_parts(self.ctx, item.source.op)?.0);
            }
        }
        let records: HashMap<OpId, RecordIndex<'_>> = sources
            .iter()
            .map(|(op, parts)| (*op, record_index(parts)))
            .collect();
        let roles: HashMap<OpId, RoleIndex<'_>> = sources
            .iter()
            .map(|(op, parts)| (*op, role_index(parts)))
            .collect();
        let mut steps = Vec::with_capacity(self.plan.items.len());
        let mut spans = Vec::with_capacity(self.plan.items.len());
        for item in &self.plan.items {
            // A rename across volumes keeps one record per role under one
            // index; the role of the item selects the record whose preserved
            // content belongs to the address being restored.
            let found = roles
                .get(&item.source.op)
                .and_then(|roles| roles.get(&(item.source.index, item.role)))
                .copied()
                .or_else(|| {
                    records
                        .get(&item.source.op)
                        .and_then(|records| records.get(&item.source.index))
                        .copied()
                });
            let first = steps.len();
            let mut own = restore_steps(self.ctx, found, item)?;
            vacate::vacate_occupied(self.ctx, &steps, &mut own)?;
            steps.extend(own);
            spans.push(first..steps.len());
        }
        declare_vacated_destinations(&mut steps);
        let program = match &self.plan.program {
            Some(program) => program.clone(),
            None => source_program(&sources, &self.plan.undo_of)?,
        };
        let request = BeginRequest {
            kind: self.plan.kind.clone(),
            session: self.plan.session.clone(),
            program,
            corrections: Vec::new(),
            bulk: self.plan.items.len() > 1,
            counts_as_step: self.plan.counts_as_step,
            preserve_budget: None,
        };
        let mut tx: Box<dyn MutationTx + 'a> = Box::new(tx::begin_linked(
            self.ctx,
            request,
            link_of(self.plan, &spans, &steps),
        ));
        let batches = batch_ends(&steps);
        if batches.len() > 1 {
            tx.allow_incremental();
        }
        let first = batches.first().copied().unwrap_or(steps.len());
        let specs: Vec<TargetSpec> = steps
            .get(..first)
            .unwrap_or_default()
            .iter()
            .map(|step| step.spec.clone())
            .collect();
        match tx.preserve(&specs) {
            // Without an entry the restoration would be applied and the sources
            // would keep their state, so a later undo would restore them again.
            Ok(_) if tx.op().is_none() => {
                self.failed = true;
                let unrecorded = conflict::unrecorded_error();
                match tx.rollback(RollbackReason::TargetFailed) {
                    Ok(_) => Err(unrecorded),
                    Err(failure) => Err(failure.with_cause(unrecorded)),
                }
            }
            Ok(preserved) => {
                self.preserved = preserved;
                self.steps = steps;
                self.spans = spans;
                self.batches = batches;
                self.tx = Some(tx);
                Ok(())
            }
            Err(error) => {
                self.failed = true;
                Err(error)
            }
        }
    }

    /// Restores the target with the number.
    fn restore(&mut self, n: usize) -> Result<TargetOutcome> {
        let span = self.spans.get(n).cloned().ok_or_else(undeclared)?;
        let mut outcome = None;
        for at in span {
            outcome = Some(self.apply_step(at)?);
        }
        outcome.ok_or_else(undeclared)
    }

    /// Commits the restore transaction and returns the executed plan.
    fn commit(self: Box<Self>) -> Result<Executed> {
        let tx = self.tx.ok_or_else(undeclared)?;
        let handle = tx.commit()?;
        let entry = handle.op.ok_or_else(undeclared)?;
        Ok(Executed {
            entry,
            restored: handle.targets,
            irreversible: handle.irreversible,
        })
    }

    /// Rolls back the restore transaction.
    fn rollback(self: Box<Self>) -> Result<RollbackReport> {
        let CtxRestore { tx, failed, .. } = *self;
        match tx {
            Some(tx) if !failed => tx.rollback(RollbackReason::TargetFailed),
            tx => Ok(RollbackReport {
                op: tx.and_then(|tx| tx.op()),
                restored: Vec::new(),
                failed: Vec::new(),
            }),
        }
    }
}

impl CtxRestore<'_> {
    /// Applies the mutation of step `at` and copies the entries of a
    /// recreated directory.
    fn apply_step(&mut self, at: usize) -> Result<TargetOutcome> {
        if at >= self.preserved.len() {
            self.preserve_batch()?;
        }
        let (Some(tx), Some(step), Some(preserved)) =
            (self.tx.as_mut(), self.steps.get(at), self.preserved.get(at))
        else {
            return Err(undeclared());
        };
        let applied = match tx.apply(preserved.index, step.mutation.clone()) {
            Ok(done) => done,
            Err(error) => {
                self.failed = true;
                return Err(error);
            }
        };
        if let (Some(tree), TargetPath::Fs(dest)) = (&step.tree, &step.spec.path) {
            let op = tx.op().ok_or_else(undeclared)?;
            copy_children(self.ctx, op, tree, dest)?;
            restore_directory_meta(self.ctx, op, dest, &step.meta)?;
        }
        Ok(TargetOutcome {
            index: preserved.index,
            path: step.spec.path.clone(),
            action: step.spec.action.clone(),
            mode: preserved.mode,
            bytes_held: preserved.bytes_held,
            before: preserved.before.clone(),
            after: Some(applied.after),
            irreversible: preserved.irreversible,
            notable: preserved.notable.clone(),
        })
    }

    /// Declares the next batch of steps, once the steps before it are
    /// applied.
    fn preserve_batch(&mut self) -> Result<()> {
        let start = self.preserved.len();
        let end = self
            .batches
            .iter()
            .copied()
            .find(|&end| end > start)
            .ok_or_else(undeclared)?;
        let specs: Vec<TargetSpec> = self
            .steps
            .get(start..end)
            .unwrap_or_default()
            .iter()
            .map(|step| step.spec.clone())
            .collect();
        let tx = self.tx.as_mut().ok_or_else(undeclared)?;
        match tx.preserve(&specs) {
            Ok(preserved) => {
                self.preserved.extend(preserved);
                Ok(())
            }
            Err(error) => {
                self.failed = true;
                Err(error)
            }
        }
    }
}

/// Ends of the batches in which the steps are declared. The transaction
/// inspects a target when it is declared, so a step whose address an earlier
/// step of the batch changes, by its own change or as the destination of a
/// rename, starts a new batch that is declared after the earlier steps are
/// applied: the undo of changes that create a file and later remove or move
/// it brings the file back and then removes it again.
pub(super) fn batch_ends(steps: &[Step]) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut changed: HashSet<TargetPath> = HashSet::new();
    for (at, step) in steps.iter().enumerate() {
        if changed.contains(&step.spec.path) {
            ends.push(at);
            changed.clear();
        }
        changed.insert(step.spec.path.clone());
        if let TargetAction::Rename { to, .. } = &step.spec.action {
            changed.insert(TargetPath::Fs(to.clone()));
        }
    }
    ends.push(steps.len());
    ends
}

/// Relation of the new entry to its sources; the source updates run inside
/// the commit, before the pending marker of the entry is removed. The entry
/// names the item it reverses once per target, so that target `n` of the
/// entry reverses `items[n]`; the newer items that a restore supersedes follow
/// the targets, so that recovery of an interrupted entry marks them undone too.
pub(super) fn link_of(
    plan: &RestorePlan,
    spans: &[std::ops::Range<usize>],
    steps: &[Step],
) -> Link {
    let sources: Vec<ItemSource> = plan.items.iter().flat_map(RestoreItem::sources).collect();
    let (scope, cause) = (plan.scope, plan.cause);
    let superseded = plan.items.iter().flat_map(|item| {
        item.also.iter().map(|source| ItemRef {
            op: source.op,
            index: source.index,
            path: item.target.path.clone(),
        })
    });
    Link {
        undo_of: plan.undo_of.clone(),
        redo_of: plan.redo_of,
        scope: Some(plan.scope),
        items: plan
            .items
            .iter()
            .zip(spans)
            .flat_map(|(item, span)| {
                span.clone().map(move |_| ItemRef {
                    op: item.source.op,
                    index: item.source.index,
                    path: item.target.path.clone(),
                })
            })
            .chain(superseded)
            .collect(),
        recorded: steps.iter().map(|step| step.meta.clone()).collect(),
        after_commit: Some(Box::new(move |ctx: &LogCtx, op: OpId| {
            update_sources(ctx, op, scope, &sources, cause)
        })),
    }
}

/// Bound program recorded by the newest source entry, for a rollback that
/// has no program of its own.
pub(super) fn source_program(
    sources: &HashMap<OpId, Vec<StoredPart>>,
    undo_of: &[OpId],
) -> Result<BoundDocument> {
    let op = undo_of.first().copied().ok_or_else(undeclared)?;
    let part = sources
        .get(&op)
        .and_then(|parts| parts.first())
        .ok_or_else(|| conflict::noop_error(op, None))?;
    serde_json::from_value(part.manifest.ast.clone())
        .map_err(|_| conflict::corrupt_error(op).with_problem("damaged_program"))
}

/// Builds the error that reports that the target cannot be restored.
pub(super) fn unsupported(target: &TargetOutcome, what: &str) -> Error {
    Error::new(
        ErrorCode::Unsupported,
        format!(
            "undo cannot restore {} ({what}); nothing changed, restore it from the data listed by history details",
            conflict::display_path(&target.path)
        ),
    )
}

/// Declarations and mutations that bring the address of an item back to the
/// state recorded before its change, from the record `found` of the item in
/// its source entry. One step restores an item, except a rename over an
/// existing entry, which takes two.
pub(super) fn restore_steps(
    ctx: &LogCtx,
    found: Option<(&EntryLayout, &TargetRecord)>,
    item: &RestoreItem,
) -> Result<Vec<Step>> {
    let target = &item.target;
    let op = item.source.op;
    let (entry, record) =
        found.ok_or_else(|| conflict::corrupt_error(op).with_problem("missing_item"))?;
    // A move across volumes has one record per volume, each for its own
    // address: the source gets its previous content back from the trash and
    // the destination returns to its state before the move (removed, or its
    // replaced content restored).
    if item.role != TargetRole::Whole {
        return restore_step(ctx, (entry, record), item).map(|step| vec![step]);
    }
    if let TargetAction::Rename { to, .. } = &target.action {
        let TargetPath::Fs(from) = &target.path else {
            return Err(unsupported(target, "rename of a provider key"));
        };
        let kept = record
            .replaced
            .as_ref()
            .filter(|replaced| replaced.exists && replaced.store != PreserveMode::None);
        return match kept {
            Some(replaced) => rename_over_steps(item, entry, replaced, (from, to)).map(Vec::from),
            None => Ok(vec![rename_step(to, from, false, item.expect.clone())]),
        };
    }
    restore_step(ctx, (entry, record), item).map(|step| vec![step])
}

/// Declares as replaced the destination of a rename that an earlier step of
/// the same transaction vacates, by renaming the entry away or by removing
/// it. The transaction checks every declaration before it applies the first
/// step, so the destination still exists when the later rename is declared,
/// as when redo repeats a rename over a file: the restore of a rename that
/// kept its replaced file in the trash of another volume removes the
/// destination, and the rename itself follows.
pub(super) fn declare_vacated_destinations(steps: &mut [Step]) {
    let mut vacated: HashSet<AbsPath> = HashSet::with_capacity(steps.len());
    for step in steps {
        let TargetSpec { path, action, .. } = &mut step.spec;
        let TargetPath::Fs(from) = path else {
            continue;
        };
        match action {
            TargetAction::Rename { to, replace } => {
                *replace |= vacated.contains(to);
                vacated.insert(from.clone());
            }
            TargetAction::Delete => {
                vacated.insert(from.clone());
            }
            _ => {}
        }
    }
}

/// Step that renames `from` to `to`; the entry at `to` may exist when
/// `replace` is set and is then preserved by the transaction.
pub(super) fn rename_step(from: &AbsPath, to: &AbsPath, replace: bool, expect: Expect) -> Step {
    Step {
        spec: TargetSpec {
            path: TargetPath::Fs(from.clone()),
            action: TargetAction::Rename {
                to: to.clone(),
                replace,
            },
            expect,
            size_hint: None,
        },
        mutation: Mutation::Rename,
        tree: None,
        meta: RecordedMeta::default(),
    }
}

/// Steps that undo a rename over a kept destination: the renamed entry
/// returns to its source name by a rename that keeps its identity, and the
/// block that holds the entry the rename displaced is renamed to the
/// destination name. The second rename declares the destination as
/// replaced; the transaction finds it vacated by the first one and keeps
/// nothing for it. Both are targets of the restoring transaction, so a
/// failure or a crash is rolled back by the log like any other change.
pub(super) fn rename_over_steps(
    item: &RestoreItem,
    entry: &EntryLayout,
    replaced: &BeforeRecord,
    (from, to): (&AbsPath, &AbsPath),
) -> Result<[Step; 2]> {
    let name = replaced.blob.as_deref().ok_or_else(|| {
        conflict::corrupt_error(item.source.op).with_problem("missing_preserved_content")
    })?;
    let kept = entry.resolve(name)?;
    Ok([
        rename_step(to, from, false, item.expect.clone()),
        rename_step(&kept, to, true, Expect::Unchecked),
    ])
}

/// The step of `item` with the given `path`, `action` and `mutation`, checked by the expectation
/// of the item and without a tree or recorded metadata.
pub(super) fn plain_step(
    item: &RestoreItem,
    path: TargetPath,
    action: TargetAction,
    mutation: Mutation,
) -> Step {
    Step {
        spec: TargetSpec {
            path,
            action,
            expect: item.expect.clone(),
            size_hint: None,
        },
        mutation,
        tree: None,
        meta: RecordedMeta::default(),
    }
}

/// The mutation that removes the target of `item`: a provider removes its own value.
pub(super) fn removal_of(item: &RestoreItem) -> Mutation {
    if matches!(item.target.path, TargetPath::Provider(_)) {
        Mutation::ProviderRemove
    } else {
        Mutation::Remove
    }
}

/// Step that brings back the address of one item other than a rename.
pub(super) fn restore_step(
    ctx: &LogCtx,
    (entry, record): (&EntryLayout, &TargetRecord),
    item: &RestoreItem,
) -> Result<Step> {
    let target = &item.target;
    let provider_state =
        matches!(target.path, TargetPath::Provider(_)) && target.mode == PreserveMode::Value;
    if !provider_state && (!record.before.exists || target.mode == PreserveMode::Created) {
        return Ok(plain_step(
            item,
            target.path.clone(),
            TargetAction::Delete,
            removal_of(item),
        ));
    }
    if let (Some(bytes), TargetPath::Fs(_)) = (&item.merged, &target.path) {
        return Ok(plain_step(
            item,
            target.path.clone(),
            TargetAction::Modify,
            Mutation::WriteBytes(bytes.clone()),
        ));
    }
    match target.mode {
        PreserveMode::Append => Ok(append_step(item, record)),
        PreserveMode::Meta => meta_restore_step(ctx, (entry, record), item),
        PreserveMode::Value | PreserveMode::Ref => {
            provider_restore_step(ctx, (entry, record), item)
        }
        PreserveMode::Moved
        | PreserveMode::Exchange
        | PreserveMode::ReplaceBackup
        | PreserveMode::Hardlink
        | PreserveMode::Clone
        | PreserveMode::Copy => preserved_content_step(ctx, (entry, record), item),
        _ => Err(unsupported(target, "nothing was preserved")),
    }
}

/// Step that cuts a file that was appended to back to its recorded length and time.
pub(super) fn append_step(item: &RestoreItem, record: &TargetRecord) -> Step {
    let mut restored = plain_step(
        item,
        item.target.path.clone(),
        TargetAction::Truncate,
        Mutation::SetLength(record.before.size.unwrap_or(0)),
    );
    restored.meta.modified_ns = record.before.modified_ns;
    restored
}

/// Step that brings back the attributes of a target from the metadata kept in the entry.
pub(super) fn meta_restore_step(
    ctx: &LogCtx,
    (entry, record): (&EntryLayout, &TargetRecord),
    item: &RestoreItem,
) -> Result<Step> {
    let target = &item.target;
    let kept = record
        .before
        .meta
        .as_deref()
        .and_then(|name| entry.resolve(name).ok())
        .and_then(|blob| manifest::read_meta(ctx.fs.as_ref(), &blob).ok());
    let change = meta_change(ctx, target, &record.before, kept.as_ref())?;
    Ok(plain_step(
        item,
        target.path.clone(),
        TargetAction::Attributes,
        Mutation::SetMeta(change),
    ))
}

/// Step that brings back the value of a provider target from the snapshot kept in the entry.
pub(super) fn provider_restore_step(
    ctx: &LogCtx,
    (entry, record): (&EntryLayout, &TargetRecord),
    item: &RestoreItem,
) -> Result<Step> {
    let target = &item.target;
    let op = item.source.op;
    let bytes = manifest::read_bytes(ctx.fs.as_ref(), &preserved_path(entry, record, op)?)?;
    let snapshot: ProviderSnapshot = serde_json::from_slice(&bytes)
        .map_err(|_| conflict::corrupt_error(op).with_problem("damaged_preserved_value"))?;
    if target.mode == PreserveMode::Value {
        // A snapshot of a subtree or of a typed value is restored by
        // its provider; a value alone cannot bring back keys, types
        // and the absence of the keys the operation created.
        return Ok(plain_step(
            item,
            target.path.clone(),
            TargetAction::Modify,
            Mutation::ProviderRestore(snapshot),
        ));
    }
    Ok(match snapshot.value {
        Some(value) => plain_step(
            item,
            target.path.clone(),
            TargetAction::Modify,
            Mutation::ProviderSet(value),
        ),
        None => plain_step(
            item,
            target.path.clone(),
            TargetAction::Delete,
            removal_of(item),
        ),
    })
}

/// Step that brings back content that the log kept as a file, a clone, a link or a moved entry,
/// or in the manifest.
pub(super) fn preserved_content_step(
    ctx: &LogCtx,
    (entry, record): (&EntryLayout, &TargetRecord),
    item: &RestoreItem,
) -> Result<Step> {
    let target = &item.target;
    let op = item.source.op;
    let shared = target.mode == PreserveMode::Moved
        && record.before.kind == Some(FileKind::File)
        && record.before.links.unwrap_or(1) > 1;
    if let (Some(bytes), TargetPath::Fs(_)) = (&record.before.inline, &target.path) {
        // Content kept in the manifest is written back from memory.
        let mut restored = plain_step(
            item,
            target.path.clone(),
            TargetAction::Modify,
            Mutation::WriteBytes(bytes.clone()),
        );
        restored.meta = RecordedMeta {
            blob: None,
            inline: record.before.plain_meta().map(Box::new),
            modified_ns: record.before.modified_ns,
        };
        return Ok(restored);
    }
    let data = preserved_path(entry, record, op)?;
    // A pipe, a socket or a device node cannot be copied; the node
    // that was moved into the trash is moved back, and so is a directory that
    // holds one, because the copy of its tree would refuse the node.
    let node = target.mode == PreserveMode::Moved
        && match record.before.kind {
            Some(FileKind::Special) => true,
            Some(FileKind::Directory) => blob::first_special_entry(ctx.fs.as_ref(), &data)
                .ok()
                .flatten()
                .is_some(),
            _ => false,
        };
    if let (true, Expect::Absent, TargetPath::Fs(path)) =
        (shared || node, &item.expect, &target.path)
    {
        return Ok(rename_step(&data, path, false, Expect::Unchecked));
    }
    let mut restored = content_step(
        ctx,
        Content {
            path: target.path.clone(),
            expect: item.expect.clone(),
            data,
            shared,
        },
        &record.before,
    )?;
    restored.meta = RecordedMeta {
        blob: record
            .before
            .meta
            .as_deref()
            .and_then(|name| entry.resolve(name).ok()),
        inline: None,
        modified_ns: record.before.modified_ns,
    };
    Ok(restored)
}

/// Where preserved or live content is put back and how it is checked.
pub(super) struct Content {
    path: TargetPath,
    expect: Expect,
    /// File or directory the content is taken from.
    data: AbsPath,
    /// The data is a name of a file that has other hard links; the restored
    /// name becomes a hard link of it instead of an independent copy.
    shared: bool,
}

/// Step that brings back content of the kind `before`: a file by copying (or
/// cloning) it into place, or by linking it when it is shared, a link by
/// recreating it, a directory by recreating it and copying its entries.
pub(super) fn content_step(ctx: &LogCtx, content: Content, before: &BeforeRecord) -> Result<Step> {
    let Content {
        path,
        expect,
        data,
        shared,
    } = content;
    let step = |action: TargetAction, mutation: Mutation, tree: Option<AbsPath>| Step {
        spec: TargetSpec {
            path: path.clone(),
            action,
            expect: expect.clone(),
            size_hint: None,
        },
        mutation,
        tree,
        meta: RecordedMeta::default(),
    };
    Ok(match before.kind {
        Some(FileKind::Directory) => step(
            TargetAction::CreateTree,
            Mutation::CreateDir {
                mode: before.mode.unwrap_or(DEFAULT_DIR_MODE),
            },
            Some(data),
        ),
        Some(kind @ (FileKind::Symlink | FileKind::Junction)) => step(
            TargetAction::Link,
            Mutation::CreateLink {
                target: ctx.fs.read_link(&data)?,
                kind: if kind == FileKind::Junction {
                    LinkKind::Junction
                } else {
                    LinkKind::SymlinkFile
                },
            },
            None,
        ),
        _ if shared => step(
            TargetAction::Link,
            Mutation::CreateHardLink { existing: data },
            None,
        ),
        _ => step(
            TargetAction::Modify,
            Mutation::CopyFrom {
                source: data,
                clone: CloneMode::Auto,
            },
            None,
        ),
    })
}

/// File of the preserved data of a record.
pub(super) fn preserved_path(
    entry: &EntryLayout,
    record: &TargetRecord,
    op: OpId,
) -> Result<AbsPath> {
    let name = record
        .before
        .blob
        .as_deref()
        .ok_or_else(|| conflict::corrupt_error(op).with_problem("missing_preserved_content"))?;
    Ok(entry.resolve(name)?)
}

/// Metadata change back to the recorded permission bits and modification
/// time; the account and group of the file are set only when they differ.
/// Extended attributes and the ACL are brought back from the metadata block
/// `kept` when it exists, only where they differ from the current ones.
pub(super) fn meta_change(
    ctx: &LogCtx,
    target: &TargetOutcome,
    before: &BeforeRecord,
    kept: Option<&ExtendedMeta>,
) -> Result<MetaChange> {
    let TargetPath::Fs(path) = &target.path else {
        return Err(unsupported(target, "metadata of a provider key"));
    };
    let current = ctx.fs.metadata(path, Follow::NoFollow)?;
    let mut change = MetaChange {
        mode: before.mode,
        uid: before.uid.filter(|uid| current.uid != Some(*uid)),
        gid: before.gid.filter(|gid| current.gid != Some(*gid)),
        modified_ns: before.modified_ns,
        ..MetaChange::default()
    };
    if let Some(kept) = kept {
        let now = ctx.fs.extended_metadata(path, Follow::NoFollow)?;
        for xattr in &kept.xattrs {
            if !now.xattrs.contains(xattr) {
                change.set_xattrs.push(xattr.clone());
            }
        }
        for xattr in &now.xattrs {
            if !kept.xattrs.iter().any(|old| old.name == xattr.name) {
                change.remove_xattrs.push(xattr.name.clone());
            }
        }
        if kept.acl.is_some() && kept.acl != now.acl {
            change.acl.clone_from(&kept.acl);
        }
        (
            change.set_windows_attributes,
            change.clear_windows_attributes,
        ) = windows_attribute_change(kept.basic.windows_attributes, now.basic.windows_attributes);
    }
    Ok(change)
}

/// Windows attributes that undo brings back besides read-only, which `mode`
/// restores: hidden, system, archive, temporary, offline and not indexed.
const RESTORED_WINDOWS_ATTRIBUTES: u32 = 0x0002 | 0x0004 | 0x0020 | 0x0100 | 0x1000 | 0x2000;

/// The Windows attributes to set and to clear so that an entry has again the
/// attributes `kept` it had; none when the metadata was not kept on Windows,
/// where every entry has at least one attribute.
fn windows_attribute_change(kept: u32, now: u32) -> (u32, u32) {
    if kept == 0 {
        return (0, 0);
    }
    let differ = (kept ^ now) & RESTORED_WINDOWS_ATTRIBUTES;
    (kept & differ, now & differ)
}

/// Puts the metadata the removed directory had on the recreated one, after its
/// entries were copied into it, because copying changes its modification
/// time. The metadata block keeps the attributes, the ACL and the account;
/// without it only the modification time is set.
pub(super) fn restore_directory_meta(
    ctx: &LogCtx,
    op: OpId,
    path: &AbsPath,
    recorded: &RecordedMeta,
) -> Result<()> {
    let fs = ctx.fs.as_ref();
    let scope = store::scope(op, ScopePurpose::Operation);
    let kept = recorded
        .blob
        .as_ref()
        .and_then(|blob| manifest::read_meta(fs, blob).ok());
    match (kept, recorded.modified_ns) {
        (Some(kept), _) => {
            fs.restore_meta(&scope, path, &kept)?;
        }
        (None, Some(modified_ns)) => {
            let change = MetaChange {
                modified_ns: Some(modified_ns),
                ..MetaChange::default()
            };
            fs.set_meta(&scope, path, &change)?;
        }
        (None, None) => {}
    }
    Ok(())
}

/// Copies the entries of a preserved directory into the recreated directory.
pub(super) fn copy_children(ctx: &LogCtx, op: OpId, from: &AbsPath, to: &AbsPath) -> Result<()> {
    let fs = ctx.fs.as_ref();
    let scope = store::scope(op, ScopePurpose::Operation);
    let mut pairs = Vec::new();
    for child in fs.read_dir(from)? {
        let name = child?.name;
        let name = name
            .to_str()
            .ok_or_else(|| FsError::new(FsErrorKind::InvalidPath, "copy", Some(from.as_path())))?;
        pairs.push((from.join_name(name)?, to.join_name(name)?));
    }
    // One copy for all the entries keeps the names of one file among them
    // hard links of one file.
    blob::copy_entries(fs, &scope, pairs)?;
    blob::sync_tree(fs, &scope, to)?;
    Ok(())
}

#[cfg(test)]
mod windows_attribute_tests {
    use super::windows_attribute_change;

    const READONLY: u32 = 0x0001;
    const HIDDEN: u32 = 0x0002;
    const ARCHIVE: u32 = 0x0020;

    #[test]
    fn the_hidden_attribute_set_by_the_operation_is_cleared() {
        assert_eq!(
            windows_attribute_change(ARCHIVE, READONLY | HIDDEN | ARCHIVE),
            (0, HIDDEN)
        );
    }

    #[test]
    fn the_hidden_attribute_cleared_by_the_operation_is_set_again() {
        assert_eq!(
            windows_attribute_change(HIDDEN | ARCHIVE, ARCHIVE),
            (HIDDEN, 0)
        );
    }

    #[test]
    fn metadata_kept_outside_windows_changes_no_attribute() {
        assert_eq!(windows_attribute_change(0, HIDDEN), (0, 0));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
