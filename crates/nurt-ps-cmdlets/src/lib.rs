// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets
// Responsibility:   Utility, provider and management cmdlets of the PowerShell 7 interpreter, executed through the Nurt engine.
// Dependencies:     nurt_ps_runtime, nurt_core, nurt_contracts, serde_json, regex, fancy_regex, jiff
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Utility, provider and management cmdlets of the PowerShell 7 interpreter
//! of Danaco Nurt.
//!
//! The utility cmdlets (`Select-Object`, `Sort-Object`, `ConvertTo-Json`,
//! `Get-Date`, `Invoke-RestMethod`, …) work on the objects of the pipeline
//! inside the interpreter. The management cmdlets (`Get-ChildItem`,
//! `Remove-Item`, `Get-Process`, `Get-Service`, …) and the providers
//! (`FileSystem`, `Environment`, `Variable`, `Function`, `Alias`,
//! `Registry`) read and change the system. Whatever touches files, the
//! clock, processes or the network goes through the system gateway by
//! building a program of the Nurt command language and running it through
//! [`nurt_ps_runtime::SystemGateway`].
//! [`EngineGateway`] implements the gateway on [`nurt_core::Engine`]; the
//! engine records every change in the operation journal, so `nurt undo`
//! reverts the changes of a script, and `-WhatIf` becomes a preview.
//!
//! [`register`] adds every cmdlet of the crate to a
//! [`nurt_ps_runtime::CommandRegistry`].

#![forbid(unsafe_code)]

pub mod clixml;
pub mod gateway;
pub mod management;
pub mod objects;
pub mod providers;
pub mod utility;

mod clock;
mod paths;
mod program;
mod support;
mod values;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

use nurt_ps_runtime::{CommandRegistry, Platform};

pub use crate::gateway::{EngineGateway, open_gateway, open_system_gateway};

/// Registers every cmdlet of the crate and its built-in aliases for
/// `platform`.
pub fn register(registry: &mut CommandRegistry, platform: Platform) {
    utility::register(registry, platform);
    management::register(registry, platform);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
