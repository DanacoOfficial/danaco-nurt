// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/checks/jobseal/src/lib.rs
// Responsibility:   Includes the job seal of the setup wizard so that its tests run on any platform.
// Dependencies:     sha2
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Test harness of the job seal.
//!
//! The module is the file of the setup wizard itself, not a copy.

#![allow(dead_code, reason = "the wizard uses items that the tests do not")]

#[path = "../../../src/core/jobseal.rs"]
mod jobseal;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
