// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-ops
// Responsibility:   Working tree changing Git operations of Danaco Nurt.
// Dependencies:     registry
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Working tree changing Git operations of Danaco Nurt.
//!
//! The crate implements `switch`, `restore`, `reset`, `merge`, `rebase`,
//! `stash`, `pull` and `push` in Rust on top of `gix`, without running an
//! external program. Every change of a working tree file goes through a
//! log mutation transaction, so the exact previous content is preserved
//! and each operation can be undone individually.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod merge;
pub mod pull;
pub mod push;
pub mod rebase;
pub mod reset;
pub mod restore;
pub mod stash;
pub mod state;
pub mod switch;

mod hint;
mod registry;

pub use registry::register;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
