// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::start
// Responsibility:   The internal command start as an entry of the table of internal commands.
// Dependencies:     launch::start
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The internal command `start`; the work is in [`crate::launch`].

use crate::builtins::Invocation;
use crate::interp::{Flow, Interpreter};
use crate::launch::start;

/// `start`: starts a program, a batch file, a document or an address.
pub(crate) fn start(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    start::run(interpreter, invocation.arguments, &invocation.io)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
