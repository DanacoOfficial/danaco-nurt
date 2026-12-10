// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-migrate::language
// Responsibility:   Script languages accepted by the migration and their detection.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Script languages accepted by the migration and their detection.

use std::fmt;
use std::path::Path;

use nurt_contracts::error::{Error, ErrorCode};

/// File extension of program files, rejected as migration input.
const PROGRAM_EXTENSION: &str = "nurt";

/// Language of a script to migrate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ScriptLanguage {
    /// POSIX shell script read with the bash grammar.
    Bash,
    /// PowerShell script.
    PowerShell,
    /// Batch file of `cmd`.
    Cmd,
}

impl ScriptLanguage {
    /// Returns the name used in reports: `bash`, `powershell` or `cmd`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::PowerShell => "powershell",
            Self::Cmd => "cmd",
        }
    }

    /// Determines the language of a script from its file name or its `#!` line.
    ///
    /// The extensions `.sh` and `.bash` select bash, `.ps1` selects PowerShell and
    /// `.bat` and `.cmd` select `cmd`.
    /// Letter case of the extension is ignored.
    /// Without a known extension, the `#!` line decides, also through `/usr/bin/env`.
    /// The programs `sh`, `bash` and `dash` select bash.
    /// The programs `pwsh` and `powershell` select PowerShell.
    ///
    /// # Errors
    ///
    /// Returns `E_ARG` when the file is a program file (`.nurt`) or when
    /// neither the extension nor the `#!` line names a supported language.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_migrate::ScriptLanguage;
    ///
    /// assert_eq!(ScriptLanguage::detect("deploy.sh", "")?, ScriptLanguage::Bash);
    /// assert_eq!(ScriptLanguage::detect("Deploy.BAT", "")?, ScriptLanguage::Cmd);
    /// assert_eq!(
    ///     ScriptLanguage::detect("deploy", "#!/usr/bin/env pwsh\n")?,
    ///     ScriptLanguage::PowerShell,
    /// );
    /// assert!(ScriptLanguage::detect("deploy.nurt", "").is_err());
    /// # Ok::<(), nurt_contracts::error::Error>(())
    /// ```
    ///
    /// The result depends on the two arguments only; the file is not read.
    pub fn detect(path: &str, source: &str) -> Result<Self, Error> {
        let extension = Path::new(path)
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase);
        match extension.as_deref() {
            Some("sh" | "bash") => return Ok(Self::Bash),
            Some("ps1") => return Ok(Self::PowerShell),
            Some("bat" | "cmd") => return Ok(Self::Cmd),
            Some(PROGRAM_EXTENSION) => {
                return Err(Error::new(
                    ErrorCode::Arg,
                    "the file is already a program; migrate a .sh, .ps1, .bat or .cmd script",
                ));
            }
            _ => {}
        }
        Self::from_shebang(source).ok_or_else(|| {
            Error::new(
                ErrorCode::Arg,
                "cannot determine the script language; use the extension .sh, .ps1, .bat or .cmd or a #! line",
            )
        })
    }

    /// Reads the language from the interpreter named in the shebang line, if there is one.
    fn from_shebang(source: &str) -> Option<Self> {
        let line = source
            .strip_prefix('\u{feff}')
            .unwrap_or(source)
            .lines()
            .next()?;
        let mut words = line.strip_prefix("#!")?.split_whitespace();
        let mut program = program_name(words.next()?);
        if program == "env" {
            program = program_name(words.find(|word| !word.starts_with('-'))?);
        }
        match program {
            "sh" | "bash" | "dash" => Some(Self::Bash),
            "pwsh" | "powershell" => Some(Self::PowerShell),
            _ => None,
        }
    }
}

impl fmt::Display for ScriptLanguage {
    /// Writes the name of the language.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Returns the file name of the program path without the `.exe` suffix.
fn program_name(word: &str) -> &str {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    name.strip_suffix(".exe").unwrap_or(name)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
