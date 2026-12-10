// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::reftable
// Responsibility:   The reftable reference storage of Git: the format of a table, its reading and its writing.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The reftable reference storage of Git (`extensions.refStorage = reftable`).
//!
//! A repository with this storage keeps its references in tables under
//! `reftable/`, listed in `reftable/tables.list`, oldest first. The modules
//! implement the format of Git (`Documentation/technical/reftable.adoc`):
//! [`codec`] the integers, [`block`] the blocks, [`table`] the reading of a
//! table, [`write`] the writing of one, [`stack`] the stack of the tables and
//! [`model`] the records.

pub(crate) mod block;
pub(crate) mod codec;
pub(crate) mod model;
pub(crate) mod reflog;
pub(crate) mod shadow;
pub(crate) mod stack;
mod sync;
pub(crate) mod table;
pub(crate) mod write;

#[cfg(test)]
mod stack_tests;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
