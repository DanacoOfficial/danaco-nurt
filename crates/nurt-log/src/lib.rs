// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-log
// Responsibility:   Command log of Danaco Nurt: sequence file, index of the operations and errors of the journal files.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Command log of Danaco Nurt.
//!
//! The journal has two parts: the command log (`nurt.log`) and the trash
//! (`nurt.trash`, crate `nurt-trash`). This crate holds the formats of the
//! command log: the sequence file with the last assigned operation number
//! ([`sequence`]) and the index of the operations of the account, one line per
//! command ([`index`]). It holds also the errors of reading a file of either
//! part ([`error`]) and the two file helpers that both parts use ([`files`]).

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod error;
pub mod files;
pub mod index;
pub mod names;
pub mod sequence;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
