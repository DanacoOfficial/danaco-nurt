// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm::semver
// Responsibility:   Versions and version ranges with the rules of node-semver.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Versions and ranges with the rules of `node-semver`, which npm uses.
//!
//! A range is a list of comparator sets joined by `||`; a version satisfies
//! the range when it satisfies every comparator of one set. A set is written
//! with blanks between comparators and may use the short forms:
//!
//! | Form | Meaning |
//! |---|---|
//! | `1.2.3`, `=1.2.3`, `v1.2.3` | exactly that version |
//! | `>1.2.3`, `>=1.2.3`, `<1.2.3`, `<=1.2.3` | a comparison |
//! | `1.2.x`, `1.x`, `*`, empty | any version with the given parts |
//! | `~1.2.3` | `>=1.2.3 <1.3.0` |
//! | `^1.2.3`, `^0.2.3`, `^0.0.3` | up to the next change of the first part that is not zero |
//! | `1.2.3 - 2.3.4` | `>=1.2.3 <=2.3.4`; a partial upper bound is rounded up |
//!
//! A version with a prerelease tag (`1.2.3-beta.1`) satisfies a set only when
//! a comparator of the set has a prerelease tag on the same major, minor and
//! patch, as in `node-semver` without `includePrerelease`.

use std::cmp::Ordering;
use std::fmt;

/// A part of a prerelease tag: a number or a word.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Identifier {
    Number(u64),
    Text(String),
}

impl Ord for Identifier {
    /// Orders the identifiers of a pre-release.
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.cmp(b),
            (Self::Number(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Number(_)) => Ordering::Greater,
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for Identifier {
    /// Orders the identifiers by `cmp`.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A version `major.minor.patch[-prerelease][+build]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// The major part.
    pub major: u64,
    /// The minor part.
    pub minor: u64,
    /// The patch part.
    pub patch: u64,
    prerelease: Vec<Identifier>,
}

impl Version {
    /// Reads a version; a leading `v` or `=` and blanks are allowed, the
    /// build metadata is ignored.
    #[must_use]
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim().trim_start_matches(['v', '=']).trim();
        let text = text.split('+').next().unwrap_or(text);
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        let prerelease = match pre {
            Some(pre) if !pre.is_empty() => pre
                .split('.')
                .map(|part| match part.parse::<u64>() {
                    Ok(number) if !part.starts_with('0') || part == "0" => {
                        Identifier::Number(number)
                    }
                    _ => Identifier::Text(part.to_owned()),
                })
                .collect(),
            Some(_) => return None,
            None => Vec::new(),
        };
        Some(Version {
            major,
            minor,
            patch,
            prerelease,
        })
    }

    /// Whether the version has a prerelease tag.
    #[must_use]
    pub fn is_prerelease(&self) -> bool {
        !self.prerelease.is_empty()
    }

    /// Reports whether the major, minor and patch numbers are equal.
    fn same_core(&self, other: &Version) -> bool {
        self.major == other.major && self.minor == other.minor && self.patch == other.patch
    }

    /// Creates the version from the three numbers.
    const fn new(major: u64, minor: u64, patch: u64) -> Version {
        Version {
            major,
            minor,
            patch,
            prerelease: Vec::new(),
        }
    }
}

impl Ord for Version {
    /// Orders the versions by the major, minor and patch numbers.
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(
                || match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (false, false) => self.prerelease.cmp(&other.prerelease),
                },
            )
    }
}

impl PartialOrd for Version {
    /// Orders the versions by `cmp`.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    /// Writes the version as `major.minor.patch` with its optional parts.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.prerelease.is_empty() {
            let parts: Vec<String> = self
                .prerelease
                .iter()
                .map(|part| match part {
                    Identifier::Number(number) => number.to_string(),
                    Identifier::Text(text) => text.clone(),
                })
                .collect();
            write!(f, "-{}", parts.join("."))?;
        }
        Ok(())
    }
}

/// An operator of a comparator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
}

/// One comparator: an operator and a version.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Comparator {
    op: Op,
    version: Version,
}

impl Comparator {
    /// Reports whether the version satisfies the comparator.
    fn matches(&self, version: &Version) -> bool {
        let ordering = version.cmp(&self.version);
        match self.op {
            Op::Lt => ordering == Ordering::Less,
            Op::Le => ordering != Ordering::Greater,
            Op::Gt => ordering == Ordering::Greater,
            Op::Ge => ordering != Ordering::Less,
            Op::Eq => ordering == Ordering::Equal,
        }
    }
}

/// A version written with missing or wildcard parts: `1`, `1.2`, `1.x`, `*`.
#[derive(Debug, Clone, Copy)]
struct Partial {
    major: Option<u64>,
    minor: Option<u64>,
    patch: Option<u64>,
}

/// A part of a partial version: `None` for a wildcard or a missing part.
fn part(text: Option<&str>) -> Option<Option<u64>> {
    match text {
        None | Some("x" | "X" | "*" | "") => Some(None),
        Some(digits) => digits.parse().ok().map(Some),
    }
}

/// Reads a partial version and its prerelease tag.
fn partial(text: &str) -> Option<(Partial, Option<Version>)> {
    let text = text.trim_start_matches(['v', '=']);
    let core = text.split(['-', '+']).next().unwrap_or(text);
    let mut parts = core.split('.');
    let major = part(parts.next())?;
    let minor = part(parts.next())?;
    let patch = part(parts.next())?;
    let full = match (major, minor, patch) {
        (Some(_), Some(_), Some(_)) => Version::parse(text),
        _ => None,
    };
    Some((
        Partial {
            major,
            minor,
            patch,
        },
        full,
    ))
}

/// Builds the comparator of the operator and the version.
fn cmp(op: Op, version: Version) -> Comparator {
    Comparator { op, version }
}

/// Expands one written comparator into comparators.
fn expand(token: &str) -> Option<Vec<Comparator>> {
    let (op, rest) = if let Some(rest) = token.strip_prefix(">=") {
        (Some(Op::Ge), rest)
    } else if let Some(rest) = token.strip_prefix("<=") {
        (Some(Op::Le), rest)
    } else if let Some(rest) = token.strip_prefix('>') {
        (Some(Op::Gt), rest)
    } else if let Some(rest) = token.strip_prefix('<') {
        (Some(Op::Lt), rest)
    } else if let Some(rest) = token.strip_prefix('~') {
        return tilde(rest.trim_start_matches('>'));
    } else if let Some(rest) = token.strip_prefix('^') {
        return caret(rest);
    } else {
        (None, token)
    };
    let (written, full) = partial(rest)?;
    match op {
        None | Some(Op::Eq) => Some(x_range(written, full)),
        Some(op) => Some(compare_partial(op, written, full)),
    }
}

/// `1.2.x` and its kin: the versions with the given parts.
fn x_range(written: Partial, full: Option<Version>) -> Vec<Comparator> {
    match (written.major, written.minor, written.patch) {
        (None, _, _) => Vec::new(),
        (Some(major), None, _) => vec![
            cmp(Op::Ge, Version::new(major, 0, 0)),
            cmp(Op::Lt, Version::new(major + 1, 0, 0)),
        ],
        (Some(major), Some(minor), None) => vec![
            cmp(Op::Ge, Version::new(major, minor, 0)),
            cmp(Op::Lt, Version::new(major, minor + 1, 0)),
        ],
        (Some(major), Some(minor), Some(patch)) => vec![cmp(
            Op::Eq,
            full.unwrap_or_else(|| Version::new(major, minor, patch)),
        )],
    }
}

/// `>1.2`, `<=1.x` and the other comparisons with a partial version.
fn compare_partial(op: Op, written: Partial, full: Option<Version>) -> Vec<Comparator> {
    let Some(major) = written.major else {
        return match op {
            Op::Lt | Op::Gt => vec![cmp(Op::Lt, Version::new(0, 0, 0))],
            _ => Vec::new(),
        };
    };
    if let Some(version) = full {
        return vec![cmp(op, version)];
    }
    let minor = written.minor;
    match op {
        Op::Gt => match minor {
            None => vec![cmp(Op::Ge, Version::new(major + 1, 0, 0))],
            Some(minor) => vec![cmp(Op::Ge, Version::new(major, minor + 1, 0))],
        },
        Op::Le => match minor {
            None => vec![cmp(Op::Lt, Version::new(major + 1, 0, 0))],
            Some(minor) => vec![cmp(Op::Lt, Version::new(major, minor + 1, 0))],
        },
        Op::Ge | Op::Lt | Op::Eq => vec![cmp(op, Version::new(major, minor.unwrap_or(0), 0))],
    }
}

/// `~1.2.3`: changes of the patch; `~1` changes of the minor.
fn tilde(text: &str) -> Option<Vec<Comparator>> {
    let (written, full) = partial(text.trim())?;
    let Some(major) = written.major else {
        return Some(Vec::new());
    };
    let lower = full.unwrap_or_else(|| {
        Version::new(
            major,
            written.minor.unwrap_or(0),
            written.patch.unwrap_or(0),
        )
    });
    let upper = match written.minor {
        None => Version::new(major + 1, 0, 0),
        Some(minor) => Version::new(major, minor + 1, 0),
    };
    Some(vec![cmp(Op::Ge, lower), cmp(Op::Lt, upper)])
}

/// `^1.2.3`: changes that keep the first part that is not zero.
fn caret(text: &str) -> Option<Vec<Comparator>> {
    let (written, full) = partial(text.trim())?;
    let Some(major) = written.major else {
        return Some(Vec::new());
    };
    let minor = written.minor;
    let patch = written.patch;
    let lower = full.unwrap_or_else(|| Version::new(major, minor.unwrap_or(0), patch.unwrap_or(0)));
    let upper = if major > 0 || minor.is_none() {
        Version::new(major + 1, 0, 0)
    } else {
        let minor = minor.unwrap_or(0);
        if minor > 0 || patch.is_none() {
            Version::new(0, minor + 1, 0)
        } else {
            Version::new(0, 0, patch.unwrap_or(0) + 1)
        }
    };
    Some(vec![cmp(Op::Ge, lower), cmp(Op::Lt, upper)])
}

/// `a - b`: the versions from `a` to `b`, a partial `b` rounded up.
fn hyphen(low: &str, high: &str) -> Option<Vec<Comparator>> {
    let (low_written, low_full) = partial(low)?;
    let (high_written, high_full) = partial(high)?;
    let mut set = Vec::new();
    if let Some(major) = low_written.major {
        set.push(cmp(
            Op::Ge,
            low_full.unwrap_or_else(|| {
                Version::new(
                    major,
                    low_written.minor.unwrap_or(0),
                    low_written.patch.unwrap_or(0),
                )
            }),
        ));
    }
    if let Some(major) = high_written.major {
        let upper = match (high_written.minor, high_written.patch, high_full) {
            (_, _, Some(version)) => cmp(Op::Le, version),
            (None, _, None) => cmp(Op::Lt, Version::new(major + 1, 0, 0)),
            (Some(minor), None, None) => cmp(Op::Lt, Version::new(major, minor + 1, 0)),
            (Some(minor), Some(patch), None) => cmp(Op::Le, Version::new(major, minor, patch)),
        };
        set.push(upper);
    }
    Some(set)
}

/// A range of versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Range {
    sets: Vec<Vec<Comparator>>,
}

impl Range {
    /// Reads a range; `None` when it is not a range of versions (a tag such
    /// as `latest`, a URL, a path or a git reference).
    #[must_use]
    pub fn parse(text: &str) -> Option<Range> {
        let mut sets = Vec::new();
        for alternative in text.split("||") {
            let alternative = alternative.trim();
            let tokens = tokens(alternative);
            let mut set = Vec::new();
            if let Some(dash) = tokens.iter().position(|token| token == "-")
                && dash > 0
                && dash + 1 < tokens.len()
            {
                set.extend(hyphen(tokens.get(dash - 1)?, tokens.get(dash + 1)?)?);
                for token in tokens
                    .iter()
                    .take(dash - 1)
                    .chain(tokens.iter().skip(dash + 2))
                {
                    set.extend(expand(token)?);
                }
            } else {
                for token in &tokens {
                    set.extend(expand(token)?);
                }
            }
            sets.push(set);
        }
        Some(Range { sets })
    }

    /// Whether `version` satisfies the range.
    #[must_use]
    pub fn matches(&self, version: &Version) -> bool {
        self.sets.iter().any(|set| {
            set.iter().all(|comparator| comparator.matches(version))
                && (!version.is_prerelease()
                    || set.iter().any(|comparator| {
                        comparator.version.is_prerelease() && comparator.version.same_core(version)
                    }))
        })
    }

    /// The highest of `versions` that satisfies the range.
    pub fn max_satisfying<'a, I>(&self, versions: I) -> Option<&'a str>
    where
        I: IntoIterator<Item = &'a str>,
    {
        versions
            .into_iter()
            .filter_map(|text| Version::parse(text).map(|version| (text, version)))
            .filter(|(_, version)| self.matches(version))
            .max_by(|(_, a), (_, b)| a.cmp(b))
            .map(|(text, _)| text)
    }
}

/// Splits a comparator set into tokens: an operator stays with its version
/// even when blanks stand between them (`>= 1.2.3`).
fn tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut pending = String::new();
    for word in text.split_whitespace() {
        if matches!(word, ">" | ">=" | "<" | "<=" | "=" | "~" | "^" | "~>") {
            pending.push_str(word);
            continue;
        }
        out.push(format!("{pending}{word}"));
        pending.clear();
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert by unwrapping")]
mod tests {
    use super::*;

    /// Reports whether the version satisfies the range.
    fn ok(range: &str, version: &str) -> bool {
        Range::parse(range)
            .unwrap()
            .matches(&Version::parse(version).unwrap())
    }

    /// Covers the case: caret tilde and x ranges.
    #[test]
    fn caret_tilde_and_x_ranges() {
        assert!(ok("^1.2.3", "1.9.0"));
        assert!(!ok("^1.2.3", "2.0.0"));
        assert!(ok("^0.2.3", "0.2.9"));
        assert!(!ok("^0.2.3", "0.3.0"));
        assert!(!ok("^0.0.3", "0.0.4"));
        assert!(ok("~1.2.3", "1.2.9"));
        assert!(!ok("~1.2.3", "1.3.0"));
        assert!(ok("1.x", "1.5.0"));
        assert!(ok("*", "3.0.0"));
        assert!(ok("", "0.0.1"));
    }

    /// Covers the case: comparisons hyphens and alternatives.
    #[test]
    fn comparisons_hyphens_and_alternatives() {
        assert!(ok(">=1.2.0 <2.0.0", "1.5.0"));
        assert!(ok(">= 1.2.0", "1.2.0"));
        assert!(ok("1.2.3 - 2.3", "2.3.9"));
        assert!(!ok("1.2.3 - 2.3", "2.4.0"));
        assert!(ok("^1.0.0 || ^2.0.0", "2.1.0"));
        assert!(!ok("<1.0.0", "1.0.0"));
    }

    /// Covers the case: prereleases need a prerelease on the same version.
    #[test]
    fn prereleases_need_a_prerelease_on_the_same_version() {
        assert!(!ok("^1.0.0", "1.1.0-beta.1"));
        assert!(ok(">=1.1.0-beta.0 <2.0.0", "1.1.0-beta.1"));
        assert!(Version::parse("1.0.0-alpha").unwrap() < Version::parse("1.0.0").unwrap());
        assert!(
            Version::parse("1.0.0-alpha.2").unwrap() < Version::parse("1.0.0-alpha.10").unwrap()
        );
    }

    /// Covers the case: the highest satisfying version is chosen.
    #[test]
    fn the_highest_satisfying_version_is_chosen() {
        let range = Range::parse("^1.2.0").unwrap();
        let versions = ["1.1.0", "1.2.5", "1.10.0", "2.0.0"];
        assert_eq!(range.max_satisfying(versions), Some("1.10.0"));
        assert!(Range::parse("latest").is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
