// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::tx::cascade
// Responsibility:   Preservation of the content of a target that the log cannot hold
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Cascade of preservation paths (see [`rescue`]).
impl Tx<'_> {
    /// Changes the target without the log of its volume, after the log
    /// failed or refused to keep its previous content: the target is marked
    /// irreversible and, when the failure is one that another place may
    /// overcome, the previous content is kept at the first path of the cascade
    /// that accepts it. Only when no path accepts it the target stays without
    /// any copy; its alert then says so and names every path that was tried.
    pub(super) fn lose(&mut self, position: usize, reason: Irreversible) {
        if let Some(target) = self.targets.get_mut(position) {
            target.degrade(reason);
        }
        let unserved = self.on_unserved_volume(position, reason);
        if unserved && self.op.is_none() {
            // The entry that names the kept content needs its number now.
            self.number().ok();
        }
        if rescue::cascades(reason) || unserved {
            self.rescue_target(position, reason);
        }
    }

    /// Whether the target lies on a volume of a class that holds no trash and
    /// that no other volume serves. The class is not a failure of the trash, but
    /// a change that the trash cannot keep otherwise is kept by the cascade of
    /// preservation paths instead of being lost.
    pub(super) fn on_unserved_volume(&self, position: usize, reason: Irreversible) -> bool {
        matches!(
            reason,
            Irreversible::TrashInactive
                | Irreversible::NetworkVolume
                | Irreversible::RemovableVolume
        ) && self
            .targets
            .get(position)
            .and_then(|target| target.path.as_ref())
            .is_some_and(|path| {
                self.class_inactive
                    .iter()
                    .any(|mount| path.starts_with(mount))
            })
    }

    /// As [`Tx::lose`] for a target that is a key of a provider: its previous
    /// value is kept as a file of the cascade.
    pub(super) fn lose_provider(&mut self, position: usize, reason: Irreversible) {
        let Some(target) = self.targets.get_mut(position) else {
            return;
        };
        target.degrade(reason);
        let Some(snapshot) = target.snapshot.clone() else {
            return;
        };
        let index = target.index();
        let label = record_path(&target.spec.path);
        if !rescue::cascades(reason) {
            return;
        }
        let Ok(bytes) = serde_json::to_vec(&snapshot) else {
            return;
        };
        let op = self.op.unwrap_or(OpId(0));
        match rescue::keep_bytes(self.ctx, op, index, &label, &bytes) {
            Ok(kept) => self.keep_note(position, kept, None),
            Err(attempts) => {
                if let Some(target) = self.targets.get_mut(position) {
                    target.attempts = attempts;
                }
            }
        }
    }

    /// Keeps the previous content of a file system target.
    pub(super) fn rescue_target(&mut self, position: usize, reason: Irreversible) {
        let Some(target) = self.targets.get(position) else {
            return;
        };
        let keeps_content = matches!(
            target.spec.action,
            TargetAction::Modify
                | TargetAction::Truncate
                | TargetAction::Append
                | TargetAction::Delete
                | TargetAction::Replace
                | TargetAction::ExternalWrite
        );
        let Some(path) = target.path.clone() else {
            return;
        };
        if target.rescued.is_some() || !target.record.before.exists || !keeps_content {
            return;
        }
        let index = target.index();
        let volume = self.volume_of(position, &path).ok();
        let subject = rescue::Subject {
            op: self.op.unwrap_or(OpId(0)),
            index,
            path: &path,
            volume: volume.as_ref(),
            space_short: reason == Irreversible::NoSpaceForCopy,
        };
        match rescue::keep(self.ctx, &subject) {
            Ok(kept) => {
                let needs_meta = self
                    .targets
                    .get(position)
                    .is_some_and(|target| target.old_meta.is_none());
                if needs_meta {
                    let meta = self.ctx.fs.extended_metadata(&path, Follow::NoFollow).ok();
                    if let Some(target) = self.targets.get_mut(position) {
                        target.old_meta = meta;
                    }
                }
                self.keep_note(position, kept, Some(path));
            }
            Err(attempts) => {
                if let Some(target) = self.targets.get_mut(position) {
                    target.attempts = attempts;
                }
            }
        }
    }

    /// Records content kept by the cascade and, when a log entry can name
    /// it, makes the entry name it. `path` is the file system path of the
    /// target.
    pub(super) fn keep_note(&mut self, position: usize, kept: rescue::Kept, path: Option<AbsPath>) {
        let Some(target) = self.targets.get_mut(position) else {
            return;
        };
        let note = LogNotable::PreviousContentRelocated {
            path: target.spec.path.clone(),
            site: kept.site,
            location: kept.location(),
            size: kept.size,
            content_hex: kept.content_hex.clone(),
        };
        target.record.notable.push(note);
        target.rescued = Some(kept);
        if path.is_some() {
            self.adopt(position);
        }
    }

    /// Makes the manifest of the entry name the file that holds the previous
    /// content of the target, so that `undo` and the recovery after a crash
    /// find it like content kept by the log itself. Returns whether the
    /// entry names it; when it cannot, the target keeps its irreversible
    /// marker and its alert tells where the content is.
    pub(super) fn adopt(&mut self, position: usize) -> bool {
        let Some(kept) = self
            .targets
            .get(position)
            .and_then(|target| target.rescued.clone())
            .filter(rescue::Kept::nameable)
        else {
            return false;
        };
        let Some(file) = kept.file.clone() else {
            return false;
        };
        if self.op.is_none() {
            return false;
        }
        let Some(part) = self.adoption_part(position) else {
            return false;
        };
        let Some(target) = self.targets.get_mut(position) else {
            return false;
        };
        let in_place = target.plan.as_ref().map_or_else(
            || target.record.before.links.unwrap_or(1) > 1,
            |plan| plan.in_place,
        );
        if matches!(
            target.spec.action,
            TargetAction::Modify | TargetAction::Truncate
        ) {
            target.plan = Some(Plan {
                exchange: Vec::new(),
                clone: false,
                in_place,
            });
            target.record.in_place = in_place;
        }
        target.part = Some(part);
        target.adopted = true;
        target.inline = false;
        target.record.irreversible = None;
        target.record.before.store = PreserveMode::Copy;
        target.record.before.blob = Some(rescue::external_name(&file));
        target.record.before.meta = None;
        target.record.before.inline = None;
        // The content lies outside the trash directory and outside its
        // budget; the notable effect of the target records its size.
        target.record.bytes_held = 0;
        self.write_adopted(position, part)
    }

    /// The part of the log that names the adopted content of a target: its own part while it works, otherwise the part on the volume of the state directory.
    fn adoption_part(&mut self, position: usize) -> Option<usize> {
        let own = self
            .targets
            .get(position)
            .and_then(|target| target.part)
            .filter(|part| self.parts.get(*part).is_some_and(|entry| !entry.broken));
        match own {
            Some(part) => Some(part),
            None => self.state_part(),
        }
    }

    /// Writes the part again when the adoption comes after the part was prepared or while the changes are applied; a halt is kept for the end of the operation, and a failed write breaks the part and degrades the target. Returns whether the adopted content is named in the entry.
    fn write_adopted(&mut self, position: usize, part: usize) -> bool {
        let late = self.phase == Phase::Applying
            || self.parts.get(part).is_some_and(|entry| entry.prepared);
        if !late {
            return true;
        }
        match self.write_prepared(part) {
            Ok(()) => true,
            Err(Fault::Halt) => {
                self.halt_pending = true;
                false
            }
            Err(Fault::Fs(_)) => {
                if let Some(entry) = self.parts.get_mut(part) {
                    entry.broken = true;
                }
                if let Some(target) = self.targets.get_mut(position) {
                    target.degrade(Irreversible::TrashError);
                }
                false
            }
        }
    }

    /// Part of the log on the volume of the state directory of the
    /// account, which names rescued content when the volume of the target
    /// cannot hold a log entry.
    pub(super) fn state_part(&mut self) -> Option<usize> {
        let volume = self.ctx.fs.volume(self.ctx.state.root()).ok()?;
        match self.part_for(&volume, None) {
            Ok(part) if self.parts.get(part).is_some_and(|entry| !entry.broken) => Some(part),
            Err(Located::Halt) => {
                self.halt_pending = true;
                None
            }
            _ => None,
        }
    }

    /// Withdraws the naming of rescued content by the entry.
    pub(super) fn disown(&mut self, position: usize) {
        if let Some(target) = self.targets.get_mut(position) {
            target.adopted = false;
        }
    }

    /// Keeps the content of the destination of a rename that is about to be
    /// replaced on a volume without a log part. The content is kept in a
    /// file and the alert of the destination names it; the entry cannot name
    /// it, so `undo` does not bring it back.
    pub(super) fn rescue_dest(&mut self, position: usize) {
        let Some(target) = self.targets.get(position) else {
            return;
        };
        let Some(dest) = target.dest.as_ref() else {
            return;
        };
        if dest.rescued.is_some() || !dest.attempts.is_empty() || !dest.record.before.exists {
            return;
        }
        let reason = dest.record.irreversible.unwrap_or(Irreversible::TrashError);
        if !rescue::cascades(reason) {
            return;
        }
        let path = dest.path.clone();
        let volume = self.ctx.fs.volume(&path).ok();
        let subject = rescue::Subject {
            op: self.op.unwrap_or(OpId(0)),
            index: target.index(),
            path: &path,
            volume: volume.as_ref(),
            space_short: reason == Irreversible::NoSpaceForCopy,
        };
        match rescue::keep(self.ctx, &subject) {
            Ok(kept) => {
                let note = LogNotable::PreviousContentRelocated {
                    path: TargetPath::Fs(path),
                    site: kept.site,
                    location: kept.location(),
                    size: kept.size,
                    content_hex: kept.content_hex.clone(),
                };
                if let Some(target) = self.targets.get_mut(position) {
                    target.record.notable.push(note);
                    if let Some(dest) = target.dest.as_mut() {
                        dest.rescued = Some(kept);
                    }
                }
            }
            Err(attempts) => {
                if let Some(dest) = self
                    .targets
                    .get_mut(position)
                    .and_then(|target| target.dest.as_mut())
                {
                    dest.attempts = attempts;
                }
            }
        }
    }

    /// Removes the content that the cascade kept for the targets of a
    /// transaction that is rolled back, or for targets that did not change.
    pub(super) fn release_rescued(&self, positions: impl Iterator<Item = usize>) {
        let fs = self.ctx.fs.as_ref();
        let scope = self.log_scope();
        for position in positions {
            let Some(target) = self.targets.get(position) else {
                continue;
            };
            let kept = target
                .rescued
                .iter()
                .chain(target.dest.as_ref().and_then(|dest| dest.rescued.as_ref()));
            for kept in kept {
                if let Some(id) = kept.memory {
                    let _ = self.ctx.rescue.take(id);
                }
                if let Some(file) = &kept.file {
                    rescue::release(fs, &scope, &[rescue::external_name(file)]);
                }
            }
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
