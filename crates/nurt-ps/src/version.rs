// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::version
// Responsibility:   The versions the pwsh personality reports.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The versions the `pwsh` personality reports: the PowerShell version it
//! is compatible with and the version of Danaco Nurt.

/// The PowerShell version the interpreter is compatible with, as `pwsh
/// -Version` prints it.
pub(crate) const POWERSHELL_VERSION: &str = "7.5.0";

/// The version of Danaco Nurt that contains the interpreter.
pub(crate) const NURT_VERSION: &str = "0.1.6";

/// The first line of the banner of the interactive session.
pub(crate) fn banner() -> String {
    format!("PowerShell {POWERSHELL_VERSION} (Danaco Nurt {NURT_VERSION})")
}

/// The output of `pwsh -Version`.
pub(crate) fn version_line() -> String {
    format!("PowerShell {POWERSHELL_VERSION}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: version line names the compatible version.
    #[test]
    fn version_line_names_the_compatible_version() {
        assert_eq!(version_line(), "PowerShell 7.5.0");
    }

    /// Covers the case: banner names both versions.
    #[test]
    fn banner_names_both_versions() {
        let text = banner();
        assert!(text.contains("7.5.0"));
        assert!(text.contains("0.1.6"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
