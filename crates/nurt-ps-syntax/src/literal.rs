// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::literal
// Responsibility:   Number constants and variable paths shared by tokens and the syntax tree.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Number constants and variable paths shared by tokens and the syntax tree.

use std::fmt;

/// Value of a number literal, typed as PowerShell types it.
///
/// `42` is [`Constant::Int32`], `3000000000` is [`Constant::Int64`], `1.5`
/// is [`Constant::Double`], `1.5d` is [`Constant::Decimal`], `10n` is
/// [`Constant::BigInt`]. Multipliers (`kb mb gb tb pb`) are applied by the
/// tokenizer. Decimal and big integer values are kept as normalized decimal
/// text because this crate has no numeric dependencies; the runtime parses
/// them into its number types.
#[derive(Clone, Debug, PartialEq)]
pub enum Constant {
    /// `[sbyte]`, suffix `y`.
    SByte(i8),
    /// `[byte]`, suffix `uy`.
    Byte(u8),
    /// `[short]`, suffix `s`.
    Int16(i16),
    /// `[ushort]`, suffix `us`.
    UInt16(u16),
    /// `[int]`, the default type of an integer literal that fits.
    Int32(i32),
    /// `[uint]`, suffix `u`.
    UInt32(u32),
    /// `[long]`, suffix `l` or an integer too large for `[int]`.
    Int64(i64),
    /// `[ulong]`, suffix `ul`.
    UInt64(u64),
    /// `[double]`, a literal with a fraction or an exponent.
    Double(f64),
    /// `[decimal]`, suffix `d`; normalized decimal text such as `"1.50"`.
    Decimal(String),
    /// `[bigint]`, suffix `n`; decimal text with an optional leading `-`.
    BigInt(String),
}

impl fmt::Display for Constant {
    /// Writes the constant in its literal form.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Constant::SByte(v) => write!(f, "{v}"),
            Constant::Byte(v) => write!(f, "{v}"),
            Constant::Int16(v) => write!(f, "{v}"),
            Constant::UInt16(v) => write!(f, "{v}"),
            Constant::Int32(v) => write!(f, "{v}"),
            Constant::UInt32(v) => write!(f, "{v}"),
            Constant::Int64(v) => write!(f, "{v}"),
            Constant::UInt64(v) => write!(f, "{v}"),
            Constant::Double(v) => write!(f, "{v}"),
            Constant::Decimal(v) | Constant::BigInt(v) => f.write_str(v),
        }
    }
}

/// Scope qualifier of a variable path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScopeQualifier {
    /// `$global:x`.
    Global,
    /// `$script:x`.
    Script,
    /// `$local:x`.
    Local,
    /// `$private:x`.
    Private,
    /// `$using:x`.
    Using,
    /// `$workflow:x` (accepted by the parser, rejected at run time).
    Workflow,
}

impl ScopeQualifier {
    /// The qualifier named `text` without the colon, compared without regard
    /// to case.
    #[must_use]
    pub fn from_name(text: &str) -> Option<ScopeQualifier> {
        match text.to_ascii_lowercase().as_str() {
            "global" => Some(ScopeQualifier::Global),
            "script" => Some(ScopeQualifier::Script),
            "local" => Some(ScopeQualifier::Local),
            "private" => Some(ScopeQualifier::Private),
            "using" => Some(ScopeQualifier::Using),
            "workflow" => Some(ScopeQualifier::Workflow),
            _ => None,
        }
    }
}

/// Path of a variable: `$x`, `$script:x`, `$env:PATH`, `${C:\file.txt}`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VariablePath {
    /// The path exactly as written between `$` (or `${`) and the end, for
    /// example `script:x` or `env:PATH`.
    pub user_path: String,
    /// Scope qualifier, when the prefix is one.
    pub scope: Option<ScopeQualifier>,
    /// Drive name, when the prefix is not a scope qualifier (`env`,
    /// `function`, `variable`, `alias`, a file system drive).
    pub drive: Option<String>,
    /// Name without the scope or drive prefix.
    pub name: String,
    /// Whether the path was written in braces: `${…}`.
    pub braced: bool,
}

impl VariablePath {
    /// Splits `user_path` into scope, drive and name the way PowerShell
    /// does: the text before the first `:` is a scope qualifier when it
    /// names one, otherwise a drive; a path without `:` is a plain name.
    #[must_use]
    pub fn parse(user_path: &str, braced: bool) -> VariablePath {
        let (scope, drive, name) = match user_path.split_once(':') {
            Some((prefix, rest)) if !prefix.is_empty() => match ScopeQualifier::from_name(prefix) {
                Some(scope) => (Some(scope), None, rest.to_owned()),
                None => (None, Some(prefix.to_owned()), rest.to_owned()),
            },
            _ => (None, None, user_path.to_owned()),
        };
        VariablePath {
            user_path: user_path.to_owned(),
            scope,
            drive,
            name,
            braced,
        }
    }

    /// Whether the path names a plain variable (no drive).
    #[must_use]
    pub fn is_variable(&self) -> bool {
        self.drive.is_none()
            || self
                .drive
                .as_deref()
                .is_some_and(|drive| drive.eq_ignore_ascii_case("variable"))
    }
}

#[cfg(test)]
mod tests {
    use super::{ScopeQualifier, VariablePath};

    /// Covers the case: splits scope drive and name.
    #[test]
    fn splits_scope_drive_and_name() {
        let script = VariablePath::parse("Script:count", false);
        assert_eq!(script.scope, Some(ScopeQualifier::Script));
        assert_eq!(script.drive, None);
        assert_eq!(script.name, "count");
        assert!(script.is_variable());

        let env = VariablePath::parse("env:PATH", false);
        assert_eq!(env.scope, None);
        assert_eq!(env.drive.as_deref(), Some("env"));
        assert_eq!(env.name, "PATH");
        assert!(!env.is_variable());

        let plain = VariablePath::parse("a b", true);
        assert_eq!(plain.name, "a b");
        assert!(plain.braced);
        assert!(plain.is_variable());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
