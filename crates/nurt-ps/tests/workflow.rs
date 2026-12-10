// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::tests::workflow
// Responsibility:   Runs a workflow with parallel, sequence, InlineScript and foreach -Parallel.
// Dependencies:     nurt_ps, nurt_ps_syntax, nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A `workflow` runs its statements, the branches of `parallel` and
//! `foreach -Parallel` give their output in the order of the branches, and
//! the variables a branch assigns are visible after the statement.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests report a failure by panicking"
)]

use nurt_ps_runtime::{BufferHost, Session};

/// Runs `source` in a fresh session and returns what it wrote to the host.
fn output_of(source: &str) -> String {
    let host = BufferHost::new();
    let options = nurt_ps::session_options(Box::new(host.clone()));
    let mut session = Session::new(options);
    let parsed = nurt_ps_syntax::parse_input(source);
    assert!(parsed.is_valid(), "syntax errors: {:?}", parsed.errors);
    session.execute(&parsed, Vec::new());
    host.output_text().replace("\r\n", "\n")
}

#[test]
fn a_workflow_runs_its_parallel_sequence_and_inline_blocks() {
    let text = output_of(
        "workflow Get-Squares {\n\
         param([int[]]$Numbers)\n\
         parallel { $x = 1; $y = 2 }\n\
         \"$x$y\"\n\
         foreach -Parallel ($n in $Numbers) { $n * $n }\n\
         sequence { 'done' }\n\
         InlineScript { 'inline' }\n\
         }\n\
         (Get-Squares -Numbers 1, 2, 3) -join ','\n",
    );
    assert_eq!(text, "12,1,4,9,done,inline\n");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
