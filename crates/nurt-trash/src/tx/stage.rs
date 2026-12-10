// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::tx::stage
// Responsibility:   Preparation and staging of the changes of the targets
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

impl Tx<'_> {
    pub(super) fn do_preserve(&mut self, specs: &[TargetSpec]) -> Result<Vec<Preserved>> {
        self.inline_batch = specs.len() >= INLINE_MIN_TARGETS;
        let start = self.targets.len();
        let mut inspected = Vec::with_capacity(specs.len());
        for (offset, spec) in specs.iter().enumerate() {
            let index = TargetIndex(u32::try_from(start + offset).unwrap_or(u32::MAX));
            inspected.push(self.inspect(index, spec)?);
        }
        if self.number().is_err() {
            return Err(self.halt());
        }
        self.targets.extend(inspected);
        let range = start..self.targets.len();
        let op_size: u64 = self
            .targets
            .iter()
            .filter(|t| t.record.before.exists)
            .map(|t| t.record.before.size.unwrap_or(0))
            .sum();
        for position in range.clone() {
            let planned = if let Some(reason) = self.unavailable.filter(|_| self.op.is_none()) {
                self.lose(position, reason);
                Ok(())
            } else if table_at(&self.targets, position)?.path.is_some() {
                self.plan_target(position, op_size)
            } else {
                self.plan_provider(position)
            };
            if planned.is_err() || self.halt_pending {
                return Err(self.halt());
            }
        }
        self.admit_inline(op_size);
        // Targets that keep their content in the manifest write no file into the
        // entry, so the entry is first written with the content in it.
        let manifest_waits = range.clone().all(|position| {
            self.targets
                .get(position)
                .is_some_and(|target| target.inline)
        });
        let steps = self
            .ctx
            .hit(FailPoint::PlanDecided, None)
            .and_then(|()| {
                if manifest_waits {
                    Ok(())
                } else {
                    self.prepare_parts(range.clone())
                }
            })
            .and_then(|()| self.preserve_content(range.clone()))
            .and_then(|degraded| {
                // The inline content is part of the manifest, so the manifest
                // is written again before the first change: a crash after a
                // change finds the previous content in the durable manifest.
                let inline = range.clone().any(|position| {
                    self.targets
                        .get(position)
                        .is_some_and(|target| target.record.before.inline.is_some())
                });
                let adopted = range.clone().any(|position| {
                    self.targets
                        .get(position)
                        .is_some_and(|target| target.adopted)
                });
                if degraded || inline || adopted {
                    self.prepare_parts(range.clone())
                } else {
                    Ok(())
                }
            });
        match steps {
            Ok(()) => {}
            Err(Fault::Halt) => return Err(self.halt()),
            Err(Fault::Fs(_)) => {
                for position in range.clone() {
                    let target = table_at(&self.targets, position)?;
                    if target.mode().is_preserved() && target.part.is_some() {
                        self.lose(position, Irreversible::TrashError);
                    }
                }
            }
        }
        if self.halt_pending {
            return Err(self.halt());
        }
        Ok(self
            .targets
            .get(range)
            .unwrap_or_default()
            .iter()
            .map(|target| Preserved {
                index: target.index(),
                volume: target
                    .part
                    .and_then(|part| self.parts.get(part))
                    .map(|entry| entry.volume.id.clone()),
                mode: target.mode(),
                bytes_held: target.record.bytes_held,
                before: target.record.before.to_state(),
                irreversible: target.irreversible(),
                notable: target.record.notable.clone(),
            })
            .collect())
    }

    pub(super) fn plan_provider(&mut self, position: usize) -> std::result::Result<(), Fault> {
        let ctx = self.ctx;
        let TargetPath::Provider(key) = table_at(&self.targets, position)?.spec.path.clone() else {
            return Ok(());
        };
        let volume = ctx
            .fs
            .volume(ctx.state.root())
            .map_err(|_| Located::Skip(Irreversible::TrashError));
        let part = match volume {
            Ok(volume) => self.part_for(&volume, None),
            Err(skip) => Err(skip),
        };
        match part {
            Ok(part) => {
                let reference = ctx.settings.reference_schemes.contains(&key.scheme);
                let target = table_at_mut(&mut self.targets, position)?;
                target.part = Some(part);
                target.record.before.store = if reference {
                    PreserveMode::Ref
                } else {
                    PreserveMode::Value
                };
                Ok(())
            }
            Err(Located::Halt) => Err(Fault::Halt),
            Err(Located::Skip(reason)) => {
                self.lose_provider(position, reason);
                Ok(())
            }
        }
    }

    pub(super) fn position(&self, index: TargetIndex) -> Result<usize> {
        let position = usize::try_from(index.0).unwrap_or(usize::MAX);
        if position < self.targets.len() {
            Ok(position)
        } else {
            Err(misuse("the target was not declared"))
        }
    }

    /// Number that names the staged files of the transaction. A transaction
    /// without a log entry has no operation number; a number taken from
    /// its identifier, with the highest bit set so that it cannot equal the
    /// number of an entry, keeps its staged files apart from those of other
    /// processes that write in the same directory.
    pub(super) fn staging_op(&self) -> OpId {
        self.op.unwrap_or_else(|| {
            let bits = self.uuid.as_u128() & u128::from(u64::MAX >> 1);
            OpId(u64::try_from(bits).unwrap_or_default() | UNLOGGED_STAGING_BIT)
        })
    }

    pub(super) fn staged_path(&self, position: usize) -> Result<AbsPath> {
        let target = table_at(&self.targets, position)?;
        let path = target.fs_path()?;
        let parent = path
            .parent()
            .ok_or_else(|| misuse("a root cannot be written"))?;
        parent
            .join_name(&layout::staged_name(self.staging_op(), target.index()))
            .map_err(|error| target_error(target.index(), error))
    }

    pub(super) fn do_stage(&mut self, index: TargetIndex) -> Result<Box<dyn WriteHandle>> {
        let position = self.position(index)?;
        if !writes_content(&table_at(&self.targets, position)?.spec.action)
            || table_at(&self.targets, position)?.spec.action == TargetAction::Append
        {
            return Err(misuse("the target was not declared for new content"));
        }
        self.phase = Phase::Applying;
        let staged = self.staged_path(position)?;
        blob::discard(self.ctx.fs.as_ref(), &self.scope(), &staged).ok();
        let handle = self
            .ctx
            .fs
            .create_new(&self.scope(), &staged)
            .map_err(|error| target_error(index, error))?;
        table_at_mut(&mut self.targets, position)?.staged = Some(staged);
        Ok(handle)
    }

    pub(super) fn do_apply(&mut self, index: TargetIndex, mutation: Mutation) -> Result<Applied> {
        let position = self.position(index)?;
        let provider = table_at(&self.targets, position)?.snapshot.is_some();
        if !accepts(
            &table_at(&self.targets, position)?.spec.action,
            &mutation,
            provider,
        ) {
            return Err(misuse("the mutation does not match the declared action"));
        }
        if !matches!(
            mutation,
            Mutation::WriteBytes(_)
                | Mutation::CommitStaged
                | Mutation::CopyFrom { .. }
                | Mutation::WriteAt { .. }
                | Mutation::SetLength(_)
        ) {
            // Other changes order their own flushes against the names that
            // deferred changes may still use.
            self.flush_unsynced()?;
        }
        self.phase = Phase::Applying;
        match mutation {
            Mutation::WriteBytes(bytes) => self.write(position, Content::Bytes(bytes)),
            Mutation::CommitStaged => self.write(position, Content::Staged),
            Mutation::CopyFrom { source, clone } => {
                self.write(position, Content::Copy { source, clone })
            }
            Mutation::WriteAt { offset, bytes } => {
                self.write(position, Content::At { offset, bytes })
            }
            Mutation::SetLength(length) => self.write(position, Content::Length(length)),
            Mutation::AppendBytes(bytes) => self.append(position, &bytes),
            Mutation::Remove => self.remove(position),
            Mutation::Rename => self.rename(position),
            Mutation::CreateDir { mode } => {
                self.create(position, |fs, scope, path| fs.create_dir(scope, path, mode))
            }
            Mutation::CreateNode { node, mode } => self.create(position, |fs, scope, path| {
                fs.create_node(scope, path, node, mode)
            }),
            Mutation::CreateLink { target, kind } => self.create(position, |fs, scope, path| {
                fs.create_link(scope, &target, path, kind)
            }),
            Mutation::CreateHardLink { existing } => self.create(position, |fs, scope, path| {
                fs.hard_link(scope, &existing, path)
            }),
            Mutation::SetMeta(change) => {
                let target = table_at(&self.targets, position)?;
                self.check_expect(target)?;
                let path = target.fs_path()?.clone();
                let fs = self.ctx.fs.as_ref();
                fs.set_meta(&self.scope(), &path, &change)
                    .map_err(|error| target_error(index, error))?;
                table_at_mut(&mut self.targets, position)?.changed = true;
                blob::sync_entry(fs, &self.scope(), &path)
                    .map_err(|error| target_error(index, error))?;
                self.finish(position, None)
            }
            Mutation::ProviderSet(value) => self.provider(position, ProviderChange::Set(value)),
            Mutation::ProviderRemove => self.provider(position, ProviderChange::Remove),
            Mutation::ProviderCopy(from) => self.provider(position, ProviderChange::Copy(from)),
            Mutation::ProviderRestore(snapshot) => {
                self.provider(position, ProviderChange::Restore(snapshot))
            }
            _ => Err(misuse("the mutation is not supported")),
        }
    }

    pub(super) fn finish(&mut self, position: usize, hash: Option<ContentHash>) -> Result<Applied> {
        let index = table_at(&self.targets, position)?.index();
        let after = match table_at(&self.targets, position)?.path.clone() {
            Some(path) => {
                let mut after = after_record(self.ctx, &path, hash)
                    .map_err(|error| target_error(index, error))?;
                after.content = self.kept_content(position, &path, &after);
                after
            }
            None => AfterRecord {
                exists: true,
                ..AfterRecord::default()
            },
        };
        let state = after.to_state();
        table_at_mut(&mut self.targets, position)?.record.after = Some(after);
        Ok(Applied {
            index,
            after: state,
        })
    }

    /// Content of the file after a change of its content, kept in the manifest
    /// as the common ancestor of the merge that `undo` makes when the file
    /// changed later. Only small text files are kept, within a budget per
    /// operation; `None` for every other target.
    pub(super) fn kept_content(
        &self,
        position: usize,
        path: &AbsPath,
        after: &AfterRecord,
    ) -> Option<Vec<u8>> {
        if !matches!(
            self.targets.get(position)?.spec.action,
            TargetAction::Modify | TargetAction::Append | TargetAction::Truncate
        ) || after.kind != Some(FileKind::File)
        {
            return None;
        }
        let size = after.size.filter(|size| *size <= AFTER_CONTENT_LIMIT)?;
        let kept: u64 = self
            .targets
            .iter()
            .filter_map(|target| target.record.after.as_ref()?.content.as_ref())
            .map(|content| u64::try_from(content.len()).unwrap_or(u64::MAX))
            .sum();
        if kept.saturating_add(size) > AFTER_CONTENT_BUDGET {
            return None;
        }
        let bytes = manifest::read_bytes(self.ctx.fs.as_ref(), path).ok()?;
        let unchanged = Some(ContentHash(Sha256::digest(&bytes).into())) == after.hash;
        (unchanged && !bytes.contains(&0) && std::str::from_utf8(&bytes).is_ok()).then_some(bytes)
    }

    pub(super) fn provider(&mut self, position: usize, change: ProviderChange) -> Result<Applied> {
        let index = table_at(&self.targets, position)?.index();
        let TargetPath::Provider(key) = table_at(&self.targets, position)?.spec.path.clone() else {
            return Err(misuse("the target is not a provider key"));
        };
        let provider = self
            .ctx
            .provider(&key.scheme)
            .ok_or_else(|| misuse("the provider disappeared"))?
            .clone();
        let scope = self.scope();
        let result = match &change {
            ProviderChange::Set(value) => provider.set(&scope, &key, value),
            ProviderChange::Remove => provider.remove(&scope, &key),
            ProviderChange::Copy(from) => provider.duplicate(&scope, from, &key),
            ProviderChange::Restore(snapshot) => provider.restore(&scope, snapshot),
        };
        result.map_err(|error| target_error(index, error))?;
        table_at_mut(&mut self.targets, position)?.changed = true;
        let after = AfterRecord {
            exists: match &change {
                ProviderChange::Remove => false,
                ProviderChange::Restore(snapshot) => snapshot.existed,
                ProviderChange::Set(_) | ProviderChange::Copy(_) => true,
            },
            ..AfterRecord::default()
        };
        let state = after.to_state();
        table_at_mut(&mut self.targets, position)?.record.after = Some(after);
        Ok(Applied {
            index,
            after: state,
        })
    }

    pub(super) fn create(
        &mut self,
        position: usize,
        make: impl FnOnce(&dyn nurt_contracts::fs::FsWrite, &TxScope, &AbsPath) -> FsResult<()>,
    ) -> Result<Applied> {
        let target = table_at(&self.targets, position)?;
        let index = target.index();
        let path = target.fs_path()?.clone();
        if !(target.spec.action == TargetAction::Replace && target.changed) {
            self.check_expect(target)?;
        }
        let fs = self.ctx.fs.as_ref();
        make(fs, &self.scope(), &path).map_err(|error| target_error(index, error))?;
        self.restore_link_time(index, &path)
            .map_err(|error| target_error(index, error))?;
        let target = table_at_mut(&mut self.targets, position)?;
        target.created = true;
        target.changed = true;
        blob::sync_parents(fs, &self.scope(), &[&path])
            .map_err(|error| target_error(index, error))?;
        self.finish(position, None)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
