// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory
// Responsibility:   Active Directory and LDAP directory administration for Danaco Nurt.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Active Directory and LDAP directory administration for Danaco Nurt.
//!
//! The crate implements the `directory.*` commands: reading users, groups,
//! computers and organizational units (`directory.find`), creating, changing
//! and removing them, changing the members of a group, resetting a password
//! and enabling, disabling or unlocking an account. They replace the
//! `Get-AD*`, `New-AD*`, `Set-AD*`, `Remove-AD*`, `Add-ADGroupMember`,
//! `Remove-ADGroupMember`, `Set-ADAccountPassword`, `Enable-ADAccount`,
//! `Disable-ADAccount`, `Unlock-ADAccount` and `Search-ADAccount` cmdlets of
//! PowerShell and work on Linux, macOS and Windows alike: the connection is
//! LDAP over TLS (Rustls), authenticated by a simple bind or by Kerberos
//! (SSPI on Windows, GSSAPI with the feature `gssapi`). NTLM is recognized
//! and refused with `E_UNSUPPORTED`.
//!
//! The planning of every command works on the [`model::Directory`] trait and
//! is tested against an in-memory directory; [`ldap::LdapDirectory`] is the
//! connection to a server.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod access;
pub mod args;
pub mod change;
pub mod convert;
pub mod dn;
pub mod filter;
pub mod ldap;
pub mod link;
#[cfg(test)]
mod memory;
pub mod model;
pub mod plan;
pub mod query;
pub mod secret;
pub mod settings;
pub mod stages;
pub mod undo;

use nurt_contracts::error::Result;
use nurt_contracts::stage::StageRegistrar;

/// Adds the stages of the `directory.*` commands to `registrar`.
///
/// # Errors
///
/// Fails with the first error of the registrar, such as `E_UNKNOWN_COMMAND`
/// when a command is not in the catalog of the registry.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
///
/// use nurt_contracts::stage::StageImpl;
///
/// let mut stages: Vec<Arc<dyn StageImpl>> = Vec::new();
/// nurt_directory::register(&mut stages)?;
/// assert_eq!(stages.len(), 7);
/// assert_eq!(stages[0].descriptor().command, "directory.find");
/// # Ok::<(), nurt_contracts::error::Error>(())
/// ```
/// The example shows the use of `register`.
pub fn register(registrar: &mut dyn StageRegistrar) -> Result<()> {
    stages::stages()
        .into_iter()
        .try_for_each(|stage| registrar.register(stage))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use nurt_contracts::stage::StageImpl;

    /// Names of the commands of `catalog/directory.toml`.
    fn catalog_commands() -> BTreeSet<String> {
        let path = format!(
            "{}/../../catalog/directory.toml",
            std::env::var("CARGO_MANIFEST_DIR")
                .as_deref()
                .unwrap_or(env!("CARGO_MANIFEST_DIR"))
        );
        let table: toml::Table = std::fs::read_to_string(path).unwrap().parse().unwrap();
        table["command"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|command| command["name"].as_str())
            .map(str::to_owned)
            .collect()
    }

    /// Covers the case: registers one stage per catalog command.
    #[test]
    fn registers_one_stage_per_catalog_command() {
        let mut stages: Vec<Arc<dyn StageImpl>> = Vec::new();
        super::register(&mut stages).unwrap();
        let names: BTreeSet<String> = stages
            .iter()
            .map(|stage| stage.descriptor().command)
            .collect();
        assert_eq!(names.len(), stages.len(), "a command is registered twice");
        assert_eq!(names, catalog_commands());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
