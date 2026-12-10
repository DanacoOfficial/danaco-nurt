// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files
// Responsibility:   File and content commands of Danaco Nurt.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! File and content commands of Danaco Nurt.
//!
//! The crate implements the commands that list, find, read, search, write,
//! replace, insert, edit, copy, move, remove, rename and create files, inspect
//! and change attributes, compare and patch files, compute hashes and convert
//! encodings, and the commands of archives, compression and notebooks.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::sync::Arc;

use nurt_contracts::error::Result;
use nurt_contracts::stage::{StageImpl, StageRegistrar};

pub mod common;
pub mod fuzzy;
pub mod read;
pub mod walk;

mod commands {
    pub(crate) mod archive;
    pub(crate) mod attributes;
    pub(crate) mod compress;
    pub(crate) mod conflict;
    pub(crate) mod convert;
    pub(crate) mod copy;
    pub(crate) mod create;
    pub(crate) mod diff;
    mod diff_stat;
    pub(crate) mod edit;
    pub(crate) mod erase;
    pub(crate) mod file_types;
    pub(crate) mod find;
    pub(crate) mod hash;
    pub(crate) mod info;
    pub(crate) mod insert;
    pub(crate) mod lines;
    pub(crate) mod list;
    pub(crate) mod move_entries;
    pub(crate) mod notebook;
    pub(crate) mod patch;
    pub(crate) mod read;
    pub(crate) mod remove;
    pub(crate) mod rename;
    pub(crate) mod replace;
    pub(crate) mod search;
    pub(crate) mod validate;
    pub(crate) mod write;
}
mod details;
mod registry;
#[cfg(test)]
#[path = "registry_test.rs"]
mod registry_tests;

/// Stage implementations of the commands of this crate.
///
/// The registry selects an implementation by the command name and the input
/// record kinds of its
/// [`StageDescriptor`](nurt_contracts::stage::StageDescriptor); every
/// implementation listed here has a combination of both no other
/// implementation of this crate has.
#[must_use]
pub fn stages() -> Vec<Arc<dyn StageImpl>> {
    [
        commands::archive::stages(),
        commands::attributes::stages(),
        commands::compress::stages(),
        commands::convert::stages(),
        commands::copy::stages(),
        commands::create::stages(),
        commands::diff::stages(),
        commands::edit::stages(),
        commands::erase::stages(),
        commands::find::stages(),
        commands::hash::stages(),
        commands::info::stages(),
        commands::insert::stages(),
        commands::lines::stages(),
        commands::list::stages(),
        commands::move_entries::stages(),
        commands::notebook::stages(),
        commands::patch::stages(),
        commands::read::stages(),
        commands::remove::stages(),
        commands::rename::stages(),
        commands::replace::stages(),
        commands::search::stages(),
        commands::write::stages(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Adds the stage implementations of this crate to the registry of the engine.
///
/// # Errors
///
/// Returns the first error of the registrar, for example `E_UNKNOWN_COMMAND`
/// when the catalog does not declare a command of this crate.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use nurt_contracts::stage::StageImpl;
///
/// let mut stages: Vec<Arc<dyn StageImpl>> = Vec::new();
/// nurt_files::register(&mut stages).expect("a vector accepts every stage");
/// assert_eq!(stages.len(), nurt_files::stages().len());
/// ```
/// The example shows the use of `register`.
pub fn register(registrar: &mut dyn StageRegistrar) -> Result<()> {
    stages()
        .into_iter()
        .try_for_each(|stage| registrar.register(stage))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::stages;

    /// Covers the case: stage descriptors are unique and usable.
    #[test]
    fn stage_descriptors_are_unique_and_usable() {
        let mut seen = HashSet::new();
        for stage in stages() {
            let descriptor = stage.descriptor();
            let key = (
                descriptor.command.clone(),
                format!("{:?}", descriptor.input),
            );
            assert!(
                seen.insert(key),
                "{} is registered twice",
                descriptor.command
            );
            assert!(
                stage.as_read().is_some() || stage.as_effect().is_some(),
                "{} has no interface",
                descriptor.command
            );
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
