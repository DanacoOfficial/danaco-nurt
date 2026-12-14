// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::help
// Responsibility:   The text of `pwsh -?`.
// Dependencies:     crate::version
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The text printed by `pwsh -?`, `-Help` and `-h`.

use crate::version;

/// The help text: usage and the options of the personality.
pub(crate) fn text() -> String {
    let mut out = version::banner();
    out.push('\n');
    out.push_str(BODY);
    out
}

/// The part of the help text that follows the banner.
const BODY: &str = "
Usage: pwsh [[-File] <filePath> [args]]
            [-Command { - | <string> }]
            [-EncodedCommand <Base64EncodedCommand>]
            [-ExecutionPolicy <ExecutionPolicy>] [-InputFormat {Text | XML}]
            [-NoExit] [-NoLogo] [-NonInteractive] [-NoProfile]
            [-OutputFormat {Text | XML}] [-Version]
            [-WorkingDirectory <directoryPath>]

       pwsh [-Help | -? | /?]

-File | -f
    Runs the script in the local scope, so that the functions and variables the
    script defines are not kept. The arguments after the path are bound to the
    parameters of the script. The exit code is the number of the last `exit`,
    1 after a terminating error and 0 otherwise.

-Command | -c
    Runs the text as a script; the rest of the line is joined with spaces. A
    value of `-` reads the script from the standard input. The exit code is 0
    when the last statement succeeded, 1 when it failed, and the number of an
    explicit `exit`.

-EncodedCommand | -e | -ec
    Runs a script given as Base64 text of UTF-16LE characters.

-NoProfile | -NoLogo | -NonInteractive | -NoExit
    As in PowerShell. The profile is read only by an interactive session
    without -NoProfile.

-ExecutionPolicy | -ep
    Accepted and ignored: the execution policy is always Bypass.

-InputFormat | -OutputFormat
    Text or XML. XML reads and writes the CLIXML format.

-WorkingDirectory | -wd
    Sets the working directory before the script runs.

-Version | -v
    Prints the PowerShell version and exits.

-Interactive, -STA, -MTA, -ConfigurationName, -SettingsFile, -WindowStyle,
-CustomPipeName
    Accepted; the option has no effect and a warning is written.

Exit codes: 0 success; 1 terminating error or a failed last statement of
-Command; N for `exit N`; 64 an error of the command line.
";

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: help lists the main options.
    #[test]
    fn help_lists_the_main_options() {
        let text = text();
        for option in [
            "-File",
            "-Command",
            "-EncodedCommand",
            "-OutputFormat",
            "-Version",
        ] {
            assert!(text.contains(option), "missing {option}");
        }
    }

    /// Covers the case: help starts with the banner.
    #[test]
    fn help_starts_with_the_banner() {
        assert!(text().starts_with("PowerShell 7.5.0"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
