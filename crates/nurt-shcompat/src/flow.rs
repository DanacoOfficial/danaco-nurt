// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::flow
// Responsibility:   Non-local transfers of control of the shell.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Non-local transfers of control of the shell.

/// A transfer of control that leaves the construct being evaluated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Interrupt {
    /// The shell ends with this status: `exit`, or a fatal error.
    Exit(i32),
    /// The current top-level command is abandoned and the shell goes on with the
    /// next one; the status is the status of the abandoned command.
    Discard(i32),
    /// `break`: leave this many enclosing loops.
    Break(u32),
    /// `continue`: go on with the next iteration of this many enclosing loops.
    Continue(u32),
    /// `return`: leave the function or the sourced script with this status.
    Return(i32),
}

/// Result of an evaluation that may transfer control.
pub(crate) type Flow<T> = Result<T, Interrupt>;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
