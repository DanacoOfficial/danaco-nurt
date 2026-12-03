// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost
// Responsibility:   Entry point of the node personality: options, runtime, event loop, exit codes.
// Dependencies:     nurt_interp_host, nurt_js, nurt_node_bindings
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Host of the node personality of Danaco Nurt.
//!
//! The crate starts a JavaScript runtime through `nurt-js`, installs the
//! environment and the bindings of `nurt-node-bindings`, runs the script that
//! the command line names and drives the event loop until nothing is left to
//! do. The entry point is `run(invocation)`, the function that the contract of
//! the compatibility interpreters prescribes: it returns the exit code of the
//! process.
//!
//! * [`options`]: the grammar of the command line;
//! * [`exit_code`]: the exit codes;
//! * [`version`]: the version of Node that the personality reports.

#![deny(missing_docs)]

pub mod exit_code;
pub mod options;
pub mod version;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
