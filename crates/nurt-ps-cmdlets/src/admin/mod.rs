// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin
// Responsibility:   Cmdlets of the administration modules built on the commands of the Nurt engine.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Cmdlets of the administration modules built on the commands of the Nurt
//! engine.
//!
//! Each submodule declares the cmdlets of one PowerShell module and a
//! `register` function; [`register`] calls them all. The mapping of cmdlets
//! to Nurt commands is in `admin-mapping.md` next to `Cargo.toml`.

use nurt_ps_runtime::{CommandRegistry, Platform};

pub mod active_directory;
pub mod ad_filter;
pub mod archive;
pub mod cim;
pub mod events;
pub mod hyperv;
pub mod iis;
pub mod local_accounts;
pub mod net_security;
pub mod network;
pub mod packages;
pub mod remote;
pub mod remote_wsman;
pub mod scheduled_tasks;
pub mod storage;
pub(crate) mod support;

/// Registers the cmdlets of every administration module for `platform`.
pub fn register(registry: &mut CommandRegistry, platform: Platform) {
    scheduled_tasks::register(registry, platform);
    net_security::register(registry, platform);
    storage::register(registry, platform);
    network::register(registry, platform);
    local_accounts::register(registry, platform);
    archive::register(registry, platform);
    cim::register(registry, platform);
    events::register(registry, platform);
    packages::register(registry, platform);
    active_directory::register(registry, platform);
    hyperv::register(registry, platform);
    iis::register(registry, platform);
    remote::register(registry, platform);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
