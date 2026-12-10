// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt
// Responsibility:   Entry point of the `nurt` executable, built by the `cli` feature.
// Dependencies:     nurt_cli
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Entry point of the `nurt` executable, built by the `cli` feature.

#![forbid(unsafe_code)]

use std::process::ExitCode;

/// Runs the command line of `nurt` and returns its exit code.
fn main() -> ExitCode {
    nurt_cli::main_with_program(std::env::args_os())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
