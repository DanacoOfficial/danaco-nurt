// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::dialect
// Responsibility:   The shell dialects and their selection from the program name.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The shell dialects and their selection from the program name.

use std::fmt;

/// Name of the dialect `sh` in reports and diagnostics.
const SH_NAME: &str = "sh";

/// Name of the dialect `bash` in reports and diagnostics.
const BASH_NAME: &str = "bash";

/// Dialect of the shell language that the interpreter implements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Dialect {
    /// POSIX shell command language with the extensions of `dash`.
    Sh,
    /// The language of bash 5.3.
    Bash,
}

impl Dialect {
    /// Returns the name of the dialect used in diagnostics: `sh` or `bash`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sh => SH_NAME,
            Self::Bash => BASH_NAME,
        }
    }

    /// Returns the note that a report carries for a run by this interpreter:
    /// `compat: sh` or `compat: bash`.
    #[must_use]
    pub const fn compat_label(self) -> &'static str {
        match self {
            Self::Sh => "compat: sh",
            Self::Bash => "compat: bash",
        }
    }

    /// Selects the dialect from the program name in `argv[0]`.
    ///
    /// The directory and the suffix `.exe` are ignored, and so is a leading `-`
    /// that marks a login shell. The names `sh`, `dash` and `ash` select
    /// [`Dialect::Sh`]; the names `bash` and `rbash` select [`Dialect::Bash`].
    /// Any other name returns `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_shcompat::Dialect;
    ///
    /// assert_eq!(Dialect::from_program_name("/bin/sh"), Some(Dialect::Sh));
    /// assert_eq!(Dialect::from_program_name("-bash"), Some(Dialect::Bash));
    /// assert_eq!(Dialect::from_program_name("nurt"), None);
    /// ```
    /// The example shows the use of `from_program_name`.
    #[must_use]
    pub fn from_program_name(argv0: &str) -> Option<Self> {
        let base = argv0.rsplit(['/', '\\']).next().unwrap_or(argv0);
        let base = base.strip_prefix('-').unwrap_or(base);
        let base = base.strip_suffix(".exe").unwrap_or(base);
        match base {
            "sh" | "dash" | "ash" => Some(Self::Sh),
            "bash" | "rbash" => Some(Self::Bash),
            _ => None,
        }
    }

    /// Returns whether `argv0` names a login shell, that is, begins with `-`.
    #[must_use]
    pub fn is_login_name(argv0: &str) -> bool {
        argv0
            .rsplit(['/', '\\'])
            .next()
            .is_some_and(|base| base.starts_with('-'))
    }
}

impl fmt::Display for Dialect {
    /// Formats the dialect as its name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::Dialect;

    /// Covers the case: selects dialect from program name.
    #[test]
    fn selects_dialect_from_program_name() {
        assert_eq!(Dialect::from_program_name("sh"), Some(Dialect::Sh));
        assert_eq!(
            Dialect::from_program_name("/usr/bin/dash"),
            Some(Dialect::Sh)
        );
        assert_eq!(
            Dialect::from_program_name("C:\\tools\\bash.exe"),
            Some(Dialect::Bash)
        );
        assert_eq!(Dialect::from_program_name("-sh"), Some(Dialect::Sh));
        assert_eq!(Dialect::from_program_name("zsh"), None);
    }

    /// Covers the case: recognizes login names.
    #[test]
    fn recognizes_login_names() {
        assert!(Dialect::is_login_name("-bash"));
        assert!(Dialect::is_login_name("/bin/-sh"));
        assert!(!Dialect::is_login_name("bash"));
    }

    /// Covers the case: labels follow the report format.
    #[test]
    fn labels_follow_the_report_format() {
        assert_eq!(Dialect::Sh.compat_label(), "compat: sh");
        assert_eq!(Dialect::Bash.compat_label(), "compat: bash");
        assert_eq!(Dialect::Bash.to_string(), "bash");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
