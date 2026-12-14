// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime
// Responsibility:   The part of the interpreter that runs commands: processes, builtins and the entry point.
// Dependencies:     builtins, completion, entry, exec, history, jobs, shell, sys, testexpr
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The part of the interpreter that runs commands: processes, builtins and the
//! entry point. It needs a Unix system.

use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) mod builtins;
pub(crate) mod completion;
pub(crate) mod entry;
pub(crate) mod exec;
pub(crate) mod history;
pub(crate) mod interactive;
pub(crate) mod jobs;
pub(crate) mod readline;
pub(crate) mod shell;
pub(crate) mod sys;
pub(crate) mod testexpr;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Returns a number that differs at every call in the process.
pub(crate) fn unique_number() -> u64 {
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
