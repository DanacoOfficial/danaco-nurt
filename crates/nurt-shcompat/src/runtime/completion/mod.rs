// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::completion
// Responsibility:   Programmable completion: specifications, the words that they offer and the completion of a line.
// Dependencies:     engine, generate, names, spec
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Programmable completion: the specifications that `complete` stores, the
//! words that they offer and the completion of a line of the interactive shell.

pub(crate) mod engine;
pub(crate) mod generate;
pub(crate) mod names;
pub(crate) mod spec;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
