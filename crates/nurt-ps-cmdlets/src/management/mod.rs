// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::management
// Responsibility:   Registration of the provider and management cmdlets.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The provider and management cmdlets: items and their properties, path
//! manipulation, processes, services and the computer.

use nurt_ps_runtime::{CommandRegistry, Platform};

pub(crate) mod common;
pub(crate) mod items;
pub(crate) mod machine;
pub(crate) mod pathcmds;
pub(crate) mod processes;
pub(crate) mod properties;

/// Registers the management cmdlets.
pub fn register(registry: &mut CommandRegistry, platform: Platform) {
    items::register(registry, platform);
    pathcmds::register(registry, platform);
    properties::register(registry, platform);
    processes::register(registry, platform);
    machine::register(registry, platform);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
