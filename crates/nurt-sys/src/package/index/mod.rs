// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::package::index
// Responsibility:   Readers of the local indexes of package repositories.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Readers of the local indexes of package repositories.
//!
//! The indexes are the files the managers keep after a refresh of their
//! repositories. The readers stream the entries to a sink, so that a search
//! holds only its matches in memory.

use nurt_contracts::record::PackageManager;

use super::root::HostEnv;

mod apt;
mod brew;
mod pacman;
mod repodata;
mod scoop;
mod winget;

/// Package offered by a repository.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IndexEntry {
    /// Package name.
    pub name: String,
    /// Offered version.
    pub version: String,
    /// Architecture.
    pub architecture: Option<String>,
    /// One-line description.
    pub description: Option<String>,
    /// Installed size in bytes.
    pub size: Option<u64>,
    /// Repository the entry comes from.
    pub source: String,
    /// Percentage of systems that receive the update (apt phased updates).
    pub phased: Option<u8>,
}

/// Problem found while reading an index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexWarning {
    /// Stable code of the problem.
    pub code: &'static str,
    /// Description of the problem.
    pub detail: String,
}

impl IndexWarning {
    /// Creates a warning of the report with the code and the detail.
    pub(crate) fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }
}

/// Outcome of reading the indexes of one manager.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexReport {
    /// Index files or directories that exist.
    pub sources_found: usize,
    /// Index files or directories that were read completely.
    pub sources_read: usize,
    /// Problems that did not stop the reading.
    pub warnings: Vec<IndexWarning>,
}

impl IndexReport {
    /// Adds a warning to the report.
    pub(crate) fn warn(&mut self, code: &'static str, detail: impl Into<String>) {
        self.warnings.push(IndexWarning::new(code, detail));
    }

    /// Returns `true` when indexes exist and none of them could be read.
    #[must_use]
    pub fn unreadable(&self) -> bool {
        self.sources_found > 0 && self.sources_read == 0
    }
}

/// Receiver of the entries of an index.
pub(crate) type EntrySink<'a> = &'a mut dyn FnMut(IndexEntry);

/// Reads the repository indexes of `manager` and passes every entry to
/// `sink`.
///
/// A missing index is reported with the code `no_index` and a damaged one
/// with `corrupt_index`; neither stops the reading of the other indexes.
pub fn read_indexes(env: &HostEnv, manager: PackageManager, sink: EntrySink<'_>) -> IndexReport {
    let mut report = IndexReport::default();
    match manager {
        PackageManager::Apt => apt::read(env, sink, &mut report),
        PackageManager::Dnf => repodata::read_dnf(env, sink, &mut report),
        PackageManager::Zypper => repodata::read_zypper(env, sink, &mut report),
        PackageManager::Pacman => pacman::read(env, sink, &mut report),
        PackageManager::Brew => brew::read(env, sink, &mut report),
        PackageManager::Scoop => scoop::read(env, sink, &mut report),
        PackageManager::Winget => winget::read(env, sink, &mut report),
        PackageManager::Choco => report.warn(
            "no_local_index",
            "chocolatey keeps no local index of its repositories",
        ),
        _ => report.warn("no_index", format!("{manager} has no repository index")),
    }
    if report.sources_found == 0 && report.warnings.is_empty() {
        report.warn(
            "no_index",
            format!("no repository index of {manager} found"),
        );
    }
    report
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
