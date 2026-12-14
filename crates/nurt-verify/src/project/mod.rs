// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::project
// Responsibility:   Declaration of the modules of the project check: rules, plan, steps, diagnostics and history.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The project check: one procedure that formats, builds, lints and tests a
//! project and gives one verdict.

pub(crate) mod diag;
pub(crate) mod plan;
pub(crate) mod result;
pub(crate) mod rules;
pub(crate) mod run;
pub(crate) mod spec;
pub(crate) mod steps;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
