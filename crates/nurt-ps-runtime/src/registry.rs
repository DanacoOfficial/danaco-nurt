// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-runtime::registry
// Responsibility:   Registry of the cmdlets written in Rust.
// Dependencies:     indexmap
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Registry of the cmdlets written in Rust.
//!
//! Crates that provide cmdlets (`nurt-ps-cmdlets`, `nurt-ps-modules`,
//! `nurt-ps-pester`) expose a function `register(&mut CommandRegistry)`; the
//! facade calls each of them when it creates a session. The runtime looks
//! commands up here after aliases, functions and before programs in `PATH`,
//! which is the PowerShell order (alias, function, cmdlet, external
//! command).

use std::sync::Arc;

use indexmap::IndexMap;

use crate::cmdlet::Cmdlet;
use crate::context::Platform;
use crate::value::fold_case;

/// Cmdlets and their built-in aliases.
#[derive(Clone, Default)]
pub struct CommandRegistry {
    cmdlets: IndexMap<String, Arc<dyn Cmdlet>>,
    aliases: IndexMap<String, (String, String)>,
}

impl std::fmt::Debug for CommandRegistry {
    /// Writes the debug form of the registry to the formatter.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandRegistry")
            .field("cmdlets", &self.cmdlets.len())
            .field("aliases", &self.aliases.len())
            .finish()
    }
}

/// Aliases that PowerShell 7 defines on Windows only, because on Linux and
/// macOS they would hide the programs of the same name.
pub const WINDOWS_ONLY_ALIASES: &[&str] = &[
    "ac", "cat", "clear", "compare", "cp", "cpp", "diff", "kill", "ls", "man", "mount", "mv", "ps",
    "rm", "rmdir", "sleep", "sort", "start", "tee", "write",
];

impl CommandRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        CommandRegistry::default()
    }

    /// Adds a cmdlet and its aliases for `platform`; a cmdlet that does not
    /// exist on `platform` is not added. A later registration of the same
    /// name replaces the earlier one.
    pub fn register(&mut self, cmdlet: Arc<dyn Cmdlet>, platform: Platform) {
        let info = cmdlet.info();
        if !info.platforms.contains(platform) {
            return;
        }
        for alias in info.aliases {
            let windows_only = WINDOWS_ONLY_ALIASES
                .iter()
                .any(|name| name.eq_ignore_ascii_case(alias));
            if windows_only && platform != Platform::Windows {
                continue;
            }
            self.aliases.insert(
                fold_case(alias),
                ((*alias).to_owned(), info.name.to_owned()),
            );
        }
        self.cmdlets.insert(fold_case(info.name), cmdlet);
    }

    /// The cmdlet named `name`, compared without regard to case; a name
    /// qualified by its module (`Microsoft.PowerShell.Utility\Select-Object`)
    /// is accepted.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<Arc<dyn Cmdlet>> {
        let short = name.rsplit('\\').next().unwrap_or(name);
        let found = self.cmdlets.get(&fold_case(short))?;
        match name.rsplit_once('\\') {
            Some((module, _)) if !found.info().module.eq_ignore_ascii_case(module) => None,
            _ => Some(found.clone()),
        }
    }

    /// The cmdlet name a built-in alias refers to.
    #[must_use]
    pub fn alias_target(&self, alias: &str) -> Option<&str> {
        self.aliases
            .get(&fold_case(alias))
            .map(|(_, target)| target.as_str())
    }

    /// Every built-in alias as written and its target, in registration
    /// order.
    pub fn aliases(&self) -> impl Iterator<Item = (&str, &str)> {
        self.aliases
            .values()
            .map(|(alias, target)| (alias.as_str(), target.as_str()))
    }

    /// Every cmdlet in registration order.
    pub fn cmdlets(&self) -> impl Iterator<Item = &Arc<dyn Cmdlet>> {
        self.cmdlets.values()
    }

    /// Number of cmdlets.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cmdlets.len()
    }

    /// Whether no cmdlet is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cmdlets.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::CommandRegistry;
    use crate::cmdlet::{
        Cmdlet, CmdletContext, CmdletInfo, CmdletInstance, ConfirmImpact, Platforms,
    };
    use crate::context::Platform;
    use crate::error::RuntimeError;

    struct Noop(CmdletInfo);

    struct NoopInstance;

    impl CmdletInstance for NoopInstance {
        /// Processes the input, which has no effect.
        fn process(&mut self, _cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
            Ok(())
        }
    }

    impl Cmdlet for Noop {
        /// Returns the description of the cmdlet.
        fn info(&self) -> &CmdletInfo {
            &self.0
        }
        /// Creates the instance that has no effect.
        fn create(&self) -> Box<dyn CmdletInstance> {
            Box::new(NoopInstance)
        }
    }

    /// Builds the description of the cmdlet.
    fn cmdlet(
        name: &'static str,
        aliases: &'static [&'static str],
        platforms: Platforms,
    ) -> Arc<dyn Cmdlet> {
        Arc::new(Noop(CmdletInfo {
            name,
            module: "Microsoft.PowerShell.Management",
            aliases,
            parameters: Vec::new(),
            default_parameter_set: None,
            supports_should_process: false,
            confirm_impact: ConfirmImpact::Medium,
            output_types: &[],
            platforms,
            synopsis: "Test cmdlet.",
        }))
    }

    /// Covers the case: windows only aliases are skipped elsewhere.
    #[test]
    fn windows_only_aliases_are_skipped_elsewhere() {
        let mut linux = CommandRegistry::new();
        linux.register(
            cmdlet("Get-ChildItem", &["gci", "ls", "dir"], Platforms::ALL),
            Platform::Linux,
        );
        assert_eq!(linux.alias_target("GCI"), Some("Get-ChildItem"));
        assert_eq!(linux.alias_target("ls"), None);
        let mut windows = CommandRegistry::new();
        windows.register(
            cmdlet("Get-ChildItem", &["gci", "ls", "dir"], Platforms::ALL),
            Platform::Windows,
        );
        assert_eq!(windows.alias_target("ls"), Some("Get-ChildItem"));
    }

    /// Covers the case: lookup ignores case and checks module.
    #[test]
    fn lookup_ignores_case_and_checks_module() {
        let mut registry = CommandRegistry::new();
        registry.register(cmdlet("Get-Item", &[], Platforms::ALL), Platform::Linux);
        registry.register(
            cmdlet("Get-Service", &[], Platforms::WINDOWS),
            Platform::Linux,
        );
        assert!(registry.get("get-item").is_some());
        assert!(
            registry
                .get("Microsoft.PowerShell.Management\\Get-Item")
                .is_some()
        );
        assert!(registry.get("Other.Module\\Get-Item").is_none());
        assert!(registry.get("Get-Service").is_none());
        assert_eq!(registry.len(), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
