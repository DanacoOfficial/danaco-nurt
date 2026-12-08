// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::overwrite
// Responsibility:   Selection and execution of overwrite preservation strategies.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Selection and execution of overwrite preservation strategies.
//!
//! The default strategy keeps the previous file itself (zero copied bytes):
//! the new content is written to a staged file in the directory of the
//! target, receives the metadata of the previous file and is switched in by
//! an atomic exchange of names, by a replacement with a backup name, or by a
//! hard link to the previous file followed by a rename. The previous file
//! then lives on as the blob. This applies only when the file has a single
//! name and the staged file took over every metadata element (account and
//! group of the file, permissions, ACL, extended attributes, flags). The
//! birth time and the inode number change; that is accepted.
//!
//! When the exchange is not possible, the previous content is cloned or
//! copied into the journal before the target changes. A file with several
//! hard links is always written in place after a clone or copy, so that
//! every name sees the new content.

use nurt_contracts::config::OverwriteStrategy;
use nurt_contracts::fs::{
    AbsPath, ExtendedMeta, FsFeatures, FsResult, FsWrite, RenameMode, TxScope,
};
use nurt_contracts::journal::PreserveMode;

/// Variant keeping the previous file itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Exchange {
    /// Atomic exchange of names; the previous file ends under the staged
    /// name and is then moved into the journal.
    Names,
    /// Replacement keeping the previous file under the blob name.
    Backup,
    /// Hard link from the blob to the previous file, then a rename of the
    /// staged file over the target.
    Link,
}

impl Exchange {
    /// Preserve mode recorded for the variant.
    pub(crate) fn mode(self) -> PreserveMode {
        match self {
            Self::Names => PreserveMode::Exchange,
            Self::Backup => PreserveMode::ReplaceBackup,
            Self::Link => PreserveMode::Hardlink,
        }
    }
}

/// Preservation plan of one overwritten file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    /// Variants keeping the previous file, in order of preference.
    pub(crate) exchange: Vec<Exchange>,
    /// The volume shares blocks between files.
    pub(crate) clone: bool,
    /// The new content is written into the existing file.
    pub(crate) in_place: bool,
}

impl Plan {
    /// Mode recorded in the prepared manifest.
    pub(crate) fn planned_mode(&self) -> PreserveMode {
        match self.exchange.first() {
            Some(variant) => variant.mode(),
            None if self.clone => PreserveMode::Clone,
            None => PreserveMode::Copy,
        }
    }

    /// The previous content must be cloned or copied before the change.
    pub(crate) fn copies_first(&self) -> bool {
        self.exchange.is_empty()
    }
}

/// Plans the preservation of an overwritten file with `links` names on a
/// volume with `features`.
pub(crate) fn plan(strategy: OverwriteStrategy, features: &FsFeatures, links: u64) -> Plan {
    let in_place = links > 1;
    let mut exchange = Vec::new();
    if strategy == OverwriteStrategy::Exchange && !in_place {
        if features.exchange {
            exchange.push(Exchange::Names);
        }
        if features.replace_with_backup {
            exchange.push(Exchange::Backup);
        }
        if features.hardlink {
            exchange.push(Exchange::Link);
        }
    }
    Plan {
        exchange,
        clone: features.reflink,
        in_place,
    }
}

/// Switches the staged file in by `variant`, leaving the previous file at
/// `blob`.
///
/// After a failure the target still holds the previous content, except
/// when the move of the previous file from the staged name into the journal
/// fails after an exchange; the error then tells the caller to exchange the
/// names back ([`Switch::Exchanged`]).
pub(crate) fn switch(
    fs: &dyn FsWrite,
    scope: &TxScope,
    variant: Exchange,
    target: &AbsPath,
    staged: &AbsPath,
    blob: &AbsPath,
) -> Result<(), Switch> {
    match variant {
        Exchange::Names => {
            fs.exchange(scope, staged, target).map_err(Switch::Before)?;
            fs.rename(scope, staged, blob, RenameMode::NoReplace)
                .map_err(Switch::Exchanged)
        }
        Exchange::Backup => fs
            .replace_with_backup(scope, target, staged, blob)
            .map_err(Switch::Before),
        Exchange::Link => {
            fs.hard_link(scope, target, blob).map_err(Switch::Before)?;
            // The second name of the previous file is durable before the
            // target name changes; otherwise a crash can persist the rename
            // without the link and lose the previous file.
            let switched = blob
                .parent()
                .map_or(Ok(()), |dir| fs.sync_dir(scope, &dir))
                .and_then(|()| fs.rename(scope, staged, target, RenameMode::Replace));
            if let Err(error) = switched {
                fs.remove_file(scope, blob).ok();
                return Err(Switch::Before(error));
            }
            Ok(())
        }
    }
}

/// Failure of [`switch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Switch {
    /// Nothing changed: the target holds the previous content.
    Before(nurt_contracts::fs::FsError),
    /// The names were exchanged: the target holds the new content and the
    /// staged name the previous content.
    Exchanged(nurt_contracts::fs::FsError),
}

/// Puts the previous file back after a switch whose result was rejected:
/// the new content moves to the staged name, the blob back to the target.
pub(crate) fn revert(
    fs: &dyn FsWrite,
    scope: &TxScope,
    target: &AbsPath,
    staged: &AbsPath,
    blob: &AbsPath,
) -> FsResult<()> {
    fs.rename(scope, target, staged, RenameMode::NoReplace)?;
    fs.rename(scope, blob, target, RenameMode::NoReplace)
}

/// Whether the security-relevant metadata of the switched-in file equals the
/// metadata of the previous file: account identifier, ACL and alternate
/// streams, which a replacement call may fail to carry over.
pub(crate) fn security_kept(before: &ExtendedMeta, after: &ExtendedMeta) -> bool {
    before.account_sid == after.account_sid
        && before.acl == after.acl
        && stream_names(before) == stream_names(after)
}

/// Names of the alternate streams of an entry, sorted.
fn stream_names(meta: &ExtendedMeta) -> Vec<&str> {
    let mut names: Vec<&str> = meta
        .streams
        .iter()
        .map(|stream| stream.name.as_str())
        .collect();
    names.sort_unstable();
    names
}

#[cfg(test)]
#[path = "overwrite_tests.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
