// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-modules::version
// Responsibility:   Module versions with the ordering of System.Version.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Module versions with the ordering of `System.Version`.
//!
//! A version has two to four numeric components. A missing component is
//! lower than zero, so `1.0` is lower than `1.0.0`, as in .NET.

use std::cmp::Ordering;
use std::fmt;

/// Marker of a component that the version does not have.
const ABSENT: i64 = -1;

/// A `System.Version`: `major.minor[.build[.revision]]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModuleVersion {
    parts: [i64; 4],
}

impl ModuleVersion {
    /// Version `0.0`, which a module without a manifest reports.
    pub const ZERO: ModuleVersion = ModuleVersion {
        parts: [0, 0, ABSENT, ABSENT],
    };

    /// Version of the interpreter: `7.5.0`.
    pub const POWERSHELL: ModuleVersion = ModuleVersion {
        parts: [7, 5, 0, ABSENT],
    };

    /// Parses `text` as `System.Version` does: two to four components of
    /// decimal digits separated by dots. Returns `None` for anything else.
    #[must_use]
    pub fn parse(text: &str) -> Option<ModuleVersion> {
        let mut parts = [ABSENT; 4];
        let mut count = 0usize;
        for piece in text.trim().split('.') {
            if count == parts.len() {
                return None;
            }
            if piece.is_empty() || !piece.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            *parts.get_mut(count)? = piece.parse::<i64>().ok()?;
            count += 1;
        }
        if count < 2 {
            return None;
        }
        Some(ModuleVersion { parts })
    }

    /// Parses a version that may have a single component (`7`), as the
    /// `PowerShellVersion` key of a manifest allows.
    #[must_use]
    pub fn parse_lenient(text: &str) -> Option<ModuleVersion> {
        let trimmed = text.trim();
        if trimmed.contains('.') {
            ModuleVersion::parse(trimmed)
        } else {
            ModuleVersion::parse(&format!("{trimmed}.0"))
        }
    }

    /// Number of components the version has.
    #[must_use]
    pub fn component_count(&self) -> usize {
        self.parts.iter().filter(|part| **part != ABSENT).count()
    }
}

impl PartialOrd for ModuleVersion {
    /// Compares the versions by their parts.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ModuleVersion {
    /// Compares the versions by their parts.
    fn cmp(&self, other: &Self) -> Ordering {
        self.parts.cmp(&other.parts)
    }
}

impl fmt::Display for ModuleVersion {
    /// Writes the parts of the version separated by dots.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for part in self.parts.iter().filter(|part| **part != ABSENT) {
            if !first {
                f.write_str(".")?;
            }
            write!(f, "{part}")?;
            first = false;
        }
        Ok(())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
