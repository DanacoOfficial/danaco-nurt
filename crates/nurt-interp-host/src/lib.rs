// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-interp-host
// Responsibility:   Selection of the compatibility interpreter and the shared invocation record.
// Dependencies:     command_line, invocation, os, personality
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Shared layer of the compatibility interpreters of Danaco Nurt.
//!
//! The `nurt` executable starts as `sh`, `bash`, `cmd`, `pwsh`, `node`, `npm`
//! or `npx` when it is started under that name or when the variable
//! [`PERSONALITY_VARIABLE`] names the interpreter. [`Personality`] holds the
//! selection and [`Invocation`] is the record every interpreter crate receives
//! in its `run` function.

#![deny(missing_docs)]
#![deny(unsafe_code)]

pub mod command_line;
pub mod invocation;
mod os;
pub mod personality;

pub use invocation::{IFEO_ENTRY, Invocation};
pub use personality::{
    MARKER_DIRECTORY, MARKER_EXTENSION, MARKER_USERS_EXTENSION, MARKER_VARIABLE, PERSONALITY_VARIABLE,
        Personality, WATCH_VARIABLE, marker_file,
};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
