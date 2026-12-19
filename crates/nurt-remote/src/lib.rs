// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote
// Responsibility:   The commands `remote.run` and `remote.exec`: programs run on another host through ssh or WinRM.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands `remote.run` and `remote.exec`: programs run on another host
//! through ssh or WinRM.
//!
//! `remote.run` runs a program of the language on the remote host and returns
//! its records, so that a pipeline can read the answer of another computer like
//! a local one. It talks to `nurt serve` of the remote host: through the
//! `ssh` program of the system on every host that has an SSH server, and
//! through WinRM over HTTPS on a Windows host that has no SSH server.
//! `remote.exec` runs a program or a command line of the host itself, such as
//! `uname -a`, and returns its streams and exit code.
//!
//! | Module | Content |
//! |---|---|
//! | [`args`] | the host, the transport and the credentials of a call |
//! | [`protocol`] | the messages of `nurt serve` and the reading of its answer |
//! | [`ssh`] | the command line of `ssh` and its run |
//! | [`engine`] | the temporary engine on a host without `nurt` |
//! | [`psrp`] | the messages of the PowerShell remoting protocol |
//! | [`psrp_run`] | the run of a script in a PowerShell runspace of a host |
//! | [`winrm`] | the messages of WS-Management and the run of a command |
//! | [`ntlm`] | NTLM version 2 for the authentication of WinRM |
//! | [`tls`] | the HTTP connection over TLS that NTLM needs |
//! | [`curl`] | the HTTP connection through `curl` that Kerberos needs |
//! | [`stages`] | the stages of the two commands |
//!
//! What the remote host does is recorded by the remote engine, not here: a
//! call is named irreversible before it runs, unless `dry` makes the remote
//! engine only preview the program.

pub mod args;
pub mod curl;
pub mod engine;
pub mod ntlm;
pub mod protocol;
pub mod psrp;
pub mod psrp_run;
pub mod ssh;
pub mod stages;
pub mod tls;
pub mod winrm;

use nurt_contracts::error::Result;
use nurt_contracts::stage::StageRegistrar;

/// Adds the stages of the `remote.*` commands to `registrar`.
///
/// # Errors
///
/// Fails with the first error of the registrar, such as `E_UNKNOWN_COMMAND`
/// when a command is not in the catalog of the registry.
pub fn register(registrar: &mut dyn StageRegistrar) -> Result<()> {
    stages::stages()
        .into_iter()
        .try_for_each(|stage| registrar.register(stage))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
