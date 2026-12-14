// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::assembly
// Responsibility:   Assembles a session from the crates of the interpreter.
// Dependencies:     nurt_ps_runtime, nurt_ps_bcl, nurt_ps_cmdlets, nurt_ps_modules
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Assembly of a session.
//!
//! The session gets the types of the base class library
//! ([`nurt_ps_bcl::provider`]) and, on Windows, the emulated COM classes
//! ([`nurt_ps_cmdlets::com_provider`]); the cmdlets of the utility,
//! management and administration modules and of the gallery; the module
//! loader; the gateway to the Nurt engine, through which every change of the
//! system is recorded and can be undone; and the CLIXML serializer of jobs.
//! The cmdlets of the language itself are registered by the session.

use std::sync::Arc;

use nurt_ps_modules::ModuleLoaderImpl;
use nurt_ps_runtime::{CommandRegistry, Platform, PsHost, Session, SessionOptions, TypeRegistry};

use crate::clixml::ClixmlSerializer;

/// A session and the warnings met while assembling it.
pub(crate) struct Assembled {
    /// The session.
    pub(crate) session: Session,
    /// Texts for the warning stream.
    pub(crate) warnings: Vec<String>,
}

/// Builds the session of the process around `host`.
pub(crate) fn build(host: Box<dyn PsHost>) -> Assembled {
    let (options, warnings) = options(host);
    Assembled {
        session: Session::new(options),
        warnings,
    }
}

/// The options of a session of the process around `host` and the warnings
/// met while assembling them.
pub(crate) fn options(host: Box<dyn PsHost>) -> (SessionOptions, Vec<String>) {
    let platform = Platform::current();
    let mut warnings = Vec::new();

    let types = Arc::new(TypeRegistry::new());
    types.add_provider(nurt_ps_bcl::provider());
    if platform == Platform::Windows {
        types.add_provider(nurt_ps_cmdlets::com_provider());
    }

    let mut commands = CommandRegistry::new();
    nurt_ps_cmdlets::register(&mut commands, platform);
    nurt_ps_cmdlets::register_admin(&mut commands, platform);
    nurt_ps_modules::register(&mut commands, platform);

    let mut options = SessionOptions::new(host);
    options.types = types;
    options.commands = commands;
    options.platform = platform;
    options.module_loader = Some(Arc::new(ModuleLoaderImpl::new()));
    options.serializer = Some(Arc::new(ClixmlSerializer));
    match nurt_ps_cmdlets::open_system_gateway() {
        Ok(gateway) => options.gateway = Some(gateway),
        Err(error) => warnings.push(format!(
            "The Nurt engine is not available, so the cmdlets that change the system will fail: {}",
            error.message
        )),
    }
    (options, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nurt_ps_runtime::BufferHost;

    /// Covers the case: a session runs a script.
    #[test]
    fn a_session_runs_a_script() {
        let host = BufferHost::new();
        let mut assembled = build(Box::new(host.clone()));
        let values = assembled.session.run_text("1 + 2").unwrap();
        assert_eq!(values.len(), 1);
    }

    /// Covers the case: the base class library is registered.
    #[test]
    fn the_base_class_library_is_registered() {
        let host = BufferHost::new();
        let mut assembled = build(Box::new(host));
        let values = assembled
            .session
            .run_text("[System.Math]::Max(3, 9)")
            .unwrap();
        assert_eq!(values.len(), 1);
    }

    /// Covers the case: the utility cmdlets are registered.
    #[test]
    fn the_utility_cmdlets_are_registered() {
        let host = BufferHost::new();
        let mut assembled = build(Box::new(host));
        let values = assembled
            .session
            .run_text("1, 2, 3 | Measure-Object -Sum | ForEach-Object Sum")
            .unwrap();
        assert_eq!(values.len(), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
