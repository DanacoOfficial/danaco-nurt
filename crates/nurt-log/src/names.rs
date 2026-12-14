// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-log::names
// Responsibility:   File names of the command log.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! File names of the command log.

/// Sequence file in the directory of the command log.
pub const SEQ_FILE: &str = "seq";
/// Index of the operations in the directory of the command log.
pub const INDEX_FILE: &str = "ops.jsonl";
/// Account lock in the directory of the command log; serialises the sequence
/// and the index across processes.
pub const ACCOUNT_LOCK_FILE: &str = "account.lock";

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
