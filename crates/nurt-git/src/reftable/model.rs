// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::reftable::model
// Responsibility:   Records of a reftable: reference records and log records.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Records of a reftable.
//!
//! A table holds reference records, sorted by name, and log records, sorted by
//! name and then by update index, newest first. A record of a later table of
//! the stack replaces the record of an earlier table of the same key.

/// Object name of a repository with SHA-1 names.
pub(crate) type ObjectId = [u8; 20];

/// Value of a reference record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RefValue {
    /// The reference is deleted: it hides the record of an earlier table.
    Deleted,
    /// The reference names an object.
    Id(ObjectId),
    /// The reference names a tag object and the object the tag peels to.
    Peeled {
        /// The tag object.
        id: ObjectId,
        /// The object that the tag object peels to.
        peeled: ObjectId,
    },
    /// The reference is symbolic and names another reference.
    Symref(String),
}

/// Reference record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RefRecord {
    /// Name of the reference, for example `refs/heads/main`.
    pub(crate) name: String,
    /// Update index of the change.
    pub(crate) update_index: u64,
    /// Value after the change.
    pub(crate) value: RefValue,
}

/// Entry of the log of a reference: one update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LogEntry {
    /// Object before the update.
    pub(crate) old: ObjectId,
    /// Object after the update.
    pub(crate) new: ObjectId,
    /// Name of the committer.
    pub(crate) name: String,
    /// E-mail address of the committer.
    pub(crate) email: String,
    /// Time of the update in seconds since the epoch.
    pub(crate) time: u64,
    /// Offset of the time zone in minutes.
    pub(crate) tz_offset: i16,
    /// Message of the update.
    pub(crate) message: String,
}

/// Log record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LogRecord {
    /// Name of the reference.
    pub(crate) name: String,
    /// Update index of the change.
    pub(crate) update_index: u64,
    /// The entry, or `None` for a record that deletes the entry of the same
    /// reference and update index.
    pub(crate) entry: Option<LogEntry>,
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
