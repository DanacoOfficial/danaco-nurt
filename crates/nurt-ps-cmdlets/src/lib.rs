// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets
// Responsibility:   Utility, provider, management and administration cmdlets of the PowerShell 7 interpreter, executed through the Nurt engine.
// Dependencies:     nurt_ps_runtime, nurt_core, nurt_contracts, serde_json, regex, fancy_regex, jiff
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Utility, provider, management and administration cmdlets of the
//! PowerShell 7 interpreter of Danaco Nurt.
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
//! [`admin`] holds the cmdlets of the administration modules
//! (`ScheduledTasks`, `NetSecurity`, `Storage`, `NetTCPIP`, `NetAdapter`,
//! `DnsClient`, `Microsoft.PowerShell.LocalAccounts`,
//! `Microsoft.PowerShell.Archive`, `CimCmdlets`, `PackageManagement`,
//! `ActiveDirectory`, `Hyper-V`, `IISAdministration`, `WebAdministration`)
//! and of remote execution over SSH; each turns its parameters into a
//! program of the native Nurt commands. [`com`] emulates the COM classes
//! `WScript.Shell`, `Scripting.FileSystemObject` and `Shell.Application` on
//! Nurt commands and the standard library; [`com_provider`] adds them to the
//! type registry of a session.
//!
//! [`register`] and [`register_admin`] add the cmdlets of the crate to a
//! [`nurt_ps_runtime::CommandRegistry`].

#![forbid(unsafe_code)]
#![allow(
    dead_code,
    unused_imports,
    clippy::enum_variant_names,
    clippy::ptr_arg,
    clippy::result_large_err,
    clippy::cognitive_complexity,
    clippy::type_complexity,
    reason = "the error of the PowerShell runtime carries the full error record, and the members follow the .NET API one to one; parts wait for the platforms and cmdlets that use them"
)]

pub mod admin;
pub mod clixml;
pub mod com;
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

use std::sync::Arc;

use nurt_ps_runtime::{CommandRegistry, Platform, TypeProvider};

pub use crate::gateway::{EngineGateway, open_gateway, open_system_gateway};

/// Registers every utility, provider and management cmdlet of the crate and
/// its built-in aliases for `platform`.
pub fn register(registry: &mut CommandRegistry, platform: Platform) {
    utility::register(registry, platform);
    management::register(registry, platform);
}

/// Registers the cmdlets of the administration modules for `platform`.
///
/// A cmdlet that does not exist on `platform` is not registered, as
/// [`CommandRegistry::register`] decides from the platforms of its
/// declaration.
pub fn register_admin(registry: &mut CommandRegistry, platform: Platform) {
    admin::register(registry, platform);
}

/// The provider of the emulated COM classes (`WScript.Shell`,
/// `Scripting.FileSystemObject` and `Shell.Application`), to be added to the
/// type registry of a session.
#[must_use]
pub fn com_provider() -> Arc<dyn TypeProvider> {
    com::provider()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
