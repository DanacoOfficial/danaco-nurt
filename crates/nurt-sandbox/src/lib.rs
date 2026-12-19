// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sandbox
// Responsibility:   Copy-on-write layers of programs run by `run`: the probe of the host and the commands of the layers.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Copy-on-write layers of programs run by `run`.
//!
//! A program run with `sandbox: true` writes into a layer over the real
//! file systems, and nothing reaches the real files until `sandbox.commit`
//! moves the chosen changes through the trash. This crate holds the probe of
//! the host and the commands of the layers.
//!
//! | Module | Content |
//! |---|---|
//! | [`probe`] | the facts of the host and their evaluation into the modes and the reasons |
//! | [`check`] | the command `sandbox.check` |
//! | [`layers`] | the commands `sandbox.list`, `sandbox.show` and `sandbox.discard` |
//! | [`mounts`] | the plan of the mounts of a layer |
//! | [`store`] | the store of the layers, their records, states and retention |
//!
//! The readings of the host come from the module of the system: `/proc` and
//! the search path on Linux; on another system only its name, so that every
//! command names the reason `os`.

pub mod check;
pub mod layers;
pub mod mounts;
pub mod probe;
pub mod store;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use self::linux::gather;
#[cfg(not(target_os = "linux"))]
mod stub;
#[cfg(not(target_os = "linux"))]
use self::stub::gather;

use std::sync::Arc;

use nurt_contracts::error::Result;
use nurt_contracts::stage::StageRegistrar;

/// Registers the stage of every command of the group `sandbox` with `registrar`.
///
/// # Errors
///
/// Fails with the first error of the registrar, such as `E_UNKNOWN_COMMAND`
/// when a command is not in the catalog of the registry.
pub fn register(registrar: &mut dyn StageRegistrar) -> Result<()> {
    registrar.register(Arc::new(check::Check))?;
    registrar.register(Arc::new(layers::List))?;
    registrar.register(Arc::new(layers::Show))?;
    registrar.register(Arc::new(layers::Discard))
}

/// Probes the host with `config`; `env` reads the variables of the call.
///
/// ```
/// use nurt_contracts::config::SandboxConfig;
///
/// let found = nurt_sandbox::probe_host(&SandboxConfig::default(), &|name| std::env::var(name).ok());
/// assert_eq!(found.os, std::env::consts::OS);
/// assert!(!found.available(), "the layers are off by default");
/// ```
/// The example shows the use of `probe_host`.
#[must_use]
pub fn probe_host(
    config: &nurt_contracts::config::SandboxConfig,
    env: &dyn Fn(&str) -> Option<String>,
) -> probe::Probe {
    probe::evaluate(&gather(env), config)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
