// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys
// Responsibility:   System inspection and administration for Danaco Nurt.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! System inspection and administration for Danaco Nurt.
//!
//! The crate reports processes, ports, disks, host information, environment,
//! accounts and open files, and manages services, packages, the Windows
//! registry and CIM classes on Linux, macOS and Windows. Unsafe code is limited
//! to operating system calls and every block documents its safety conditions.

#![deny(missing_docs)]
#![allow(unsafe_code, reason = "calls of the operating system")]
#![deny(clippy::undocumented_unsafe_blocks)]

pub mod accounts;
pub mod admin;
pub mod cim;
mod common;
pub mod console;
pub mod defender;
pub mod disks;
pub mod environment;
pub mod error_mode;
pub mod host;
pub mod hyperv;
pub mod iis;
pub mod open_files;
pub mod package;
pub mod ports;
pub mod processes;
pub mod registry;
pub mod services;
pub mod sleep;
pub mod stdin;
pub mod watch;

use std::sync::Arc;

use nurt_contracts::error::Result;
use nurt_contracts::stage::{StageImpl, StageRegistrar};

/// Adds the stages of the system, administration and package commands to
/// `registrar`, in the order of the catalog.
///
/// The stages read the running system; the package stages read the installed
/// packages from the databases of the package managers.
///
/// # Errors
///
/// Fails with the first error of the registrar, such as `E_UNKNOWN_COMMAND`
/// when a command is not in the catalog of the registry.
///
/// # Examples
///
/// ```
/// use std::collections::BTreeSet;
/// use std::sync::Arc;
///
/// use nurt_contracts::stage::StageImpl;
///
/// let mut stages: Vec<Arc<dyn StageImpl>> = Vec::new();
/// nurt_sys::register(&mut stages)?;
/// let commands: Vec<String> = stages
///     .iter()
///     .map(|stage| stage.descriptor().command)
///     .collect();
/// // One stage per command, the first command of the catalog first.
/// assert_eq!(commands[0], "processes");
/// assert_eq!(commands.iter().collect::<BTreeSet<_>>().len(), commands.len());
/// # Ok::<(), nurt_contracts::error::Error>(())
/// ```
pub fn register(registrar: &mut dyn StageRegistrar) -> Result<()> {
    let system: [Arc<dyn StageImpl>; 12] = [
        Arc::new(processes::Processes::new()),
        Arc::new(ports::Ports::new()),
        Arc::new(disks::Disks::new()),
        Arc::new(host::HostStage::new()),
        Arc::new(environment::EnvironmentStage::new()),
        Arc::new(environment::EnvironmentChange::set()),
        Arc::new(environment::EnvironmentChange::unset()),
        Arc::new(open_files::OpenFilesStage::new()),
        Arc::new(accounts::AccountsStage::new()),
        Arc::new(sleep::Sleep::new()),
        Arc::new(watch::Watch::new()),
        Arc::new(stdin::Stdin::new()),
    ];
    let packages = Arc::new(package::PackageEnv::system());
    system
        .into_iter()
        .chain(services::stages())
        .chain(admin::stages())
        .chain([Arc::new(cim::WindowsCim::new()) as Arc<dyn StageImpl>])
        .chain(defender::stages())
        .chain(hyperv::stages())
        .chain(iis::stages())
        .chain(package::stages(&packages))
        .try_for_each(|stage| registrar.register(stage))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use nurt_contracts::stage::StageImpl;

    /// Catalog files whose commands the crate implements.
    const CATALOG_FILES: [&str; 6] = [
        "system.toml",
        "administration.toml",
        "package.toml",
        "defender.toml",
        "hyperv.toml",
        "iis.toml",
    ];
    /// Commands of [`CATALOG_FILES`] implemented by other crates: the signals,
    /// priorities, limits and jobs of processes belong to the program host.
    const FOREIGN_COMMANDS: [&str; 9] = [
        "logs", "suspend", "resume", "signal", "signals", "renice", "disown", "exec", "limits",
    ];

    /// Names of the `[[command]]` tables of [`CATALOG_FILES`] without
    /// [`FOREIGN_COMMANDS`].
    fn catalog_commands() -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        for file in CATALOG_FILES {
            let path = format!(
                "{}/../../catalog/{file}",
                std::env::var("CARGO_MANIFEST_DIR")
                    .as_deref()
                    .unwrap_or(env!("CARGO_MANIFEST_DIR"))
            );
            let table: toml::Table = std::fs::read_to_string(path).unwrap().parse().unwrap();
            for command in table["command"].as_array().unwrap() {
                let name = command["name"].as_str().unwrap();
                if !FOREIGN_COMMANDS.contains(&name) {
                    names.insert(name.to_owned());
                }
            }
        }
        names
    }

    #[test]
    fn registers_one_stage_per_catalog_command() {
        let mut stages: Vec<Arc<dyn StageImpl>> = Vec::new();
        super::register(&mut stages).unwrap();
        let names: Vec<String> = stages
            .iter()
            .map(|stage| stage.descriptor().command)
            .collect();
        let unique: BTreeSet<String> = names.iter().cloned().collect();
        assert_eq!(unique.len(), names.len(), "a command is registered twice");
        let mut expected = catalog_commands();
        // `stop` is shared with the program host: this crate stops services.
        expected.insert("stop".to_owned());
        assert_eq!(unique, expected);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
