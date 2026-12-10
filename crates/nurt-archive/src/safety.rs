// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-archive::safety
// Responsibility:   Containment of archive members in the destination directory.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Containment of archive members in the destination directory.
//!
//! Every member path and link target is checked lexically, before anything
//! is written. A member is rejected when its path could resolve outside the
//! destination on any of the supported systems: a `..` component, an
//! absolute path, a drive letter, a `\` separator, a path that passes
//! through a symbolic link created by the same archive, a symbolic link
//! whose target leaves the destination, or a hard link to a file that is
//! not extracted from the archive.
//!
//! The checks do not inspect the destination on disk; links that already
//! exist there are handled when the files are written.

use std::collections::HashSet;

use crate::list::{Member, MemberKind};

/// Reason why a member cannot be extracted inside the destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Violation {
    /// A path component is `..`, or consists only of dots and spaces,
    /// which Windows reads as `..`.
    ParentComponent,
    /// The path starts with `/`.
    Absolute,
    /// The path starts with a drive letter such as `C:`.
    DriveLetter,
    /// The path contains `\`, a separator on Windows.
    Backslash,
    /// The name is empty, contains NUL or is not valid UTF-8.
    InvalidName,
    /// A symbolic link points outside the destination, is absolute, or its
    /// target leaves and re-enters a directory (`a/../b`).
    LinkOutside,
    /// The path passes through a symbolic link created by the archive.
    ThroughLink,
    /// A hard link refers to a file that is not extracted before it from
    /// the same archive.
    HardLinkOutside,
}

impl Violation {
    /// Stable name used in listings of skipped members (`parent_component`,
    /// `absolute`, `drive_letter`, `backslash`, `invalid_name`,
    /// `link_outside`, `through_link`, `hard_link_outside`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::ParentComponent => "parent_component",
            Self::Absolute => "absolute",
            Self::DriveLetter => "drive_letter",
            Self::Backslash => "backslash",
            Self::InvalidName => "invalid_name",
            Self::LinkOutside => "link_outside",
            Self::ThroughLink => "through_link",
            Self::HardLinkOutside => "hard_link_outside",
        }
    }

    /// Whether `allow_outside: true` lets the member be extracted anyway;
    /// a name that cannot be represented is never extracted.
    #[must_use]
    pub fn is_waivable(self) -> bool {
        self != Self::InvalidName
    }

    /// Returns the description of the violation.
    pub(crate) fn describe(self) -> &'static str {
        match self {
            Self::ParentComponent => "it contains a `..` component",
            Self::Absolute => "it is absolute",
            Self::DriveLetter => "it starts with a drive letter",
            Self::Backslash => "it contains `\\`",
            Self::InvalidName => "it is empty, contains NUL or is not valid UTF-8",
            Self::LinkOutside => "the link target leaves the destination",
            Self::ThroughLink => "it passes through a symbolic link of the archive",
            Self::HardLinkOutside => "the hard link refers to a file outside the archive",
        }
    }
}

/// Splits a relative archive path into its components, dropping `.` and
/// empty components.
///
/// # Errors
///
/// Returns the first [`Violation`] found in the path.
pub(crate) fn components(path: &str) -> Result<Vec<&str>, Violation> {
    if path.contains('\0') {
        return Err(Violation::InvalidName);
    }
    if path.contains('\\') {
        return Err(Violation::Backslash);
    }
    if path.starts_with('/') {
        return Err(Violation::Absolute);
    }
    if has_drive_letter(path) {
        return Err(Violation::DriveLetter);
    }
    let parts: Vec<&str> = path
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.iter().any(|part| is_parent(part)) {
        return Err(Violation::ParentComponent);
    }
    Ok(parts)
}

/// Reports whether the path starts with a drive letter.
fn has_drive_letter(path: &str) -> bool {
    let bytes = path.as_bytes();
    matches!(bytes, [first, b':', ..] if first.is_ascii_alphabetic())
}

/// `..` and the names Windows reduces to it by dropping trailing dots and
/// spaces.
fn is_parent(part: &str) -> bool {
    part != "." && part.contains("..") && part.chars().all(|c| c == '.' || c == ' ')
}

/// Key under which two paths name the same file on a case-insensitive
/// volume that ignores trailing dots and spaces.
fn alias_key(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| part.trim_end_matches(['.', ' ']).to_lowercase())
        .collect::<Vec<_>>()
        .join("/")
}

/// Selection and rewriting of member paths during extraction.
#[derive(Clone, Copy, Default)]
pub struct Rules<'f> {
    /// Selects members by their archive path; `None` selects every member.
    pub only: Option<&'f dyn Fn(&str) -> bool>,
    /// Number of leading path components removed from every member path
    /// and hard link target.
    pub strip_components: usize,
    /// Extract members that would otherwise be rejected, except
    /// [`Violation::InvalidName`].
    pub allow_outside: bool,
}

impl std::fmt::Debug for Rules<'_> {
    /// Writes the debug form of the rules.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Rules")
            .field("only", &self.only.is_some())
            .field("strip_components", &self.strip_components)
            .field("allow_outside", &self.allow_outside)
            .finish()
    }
}

/// Reason why a member is not extracted although it is not rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkipReason {
    /// The member does not match `only`.
    NotSelected,
    /// `strip_components` removes every component of the path.
    Stripped,
    /// The path names the destination itself, for example `./`.
    Root,
    /// The member is a device, FIFO or another special file.
    Special,
}

/// Outcome of checking one member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Verdict {
    Extract {
        dest: String,
        hard_link_to: Option<String>,
        waived: Option<Violation>,
    },
    Skip(SkipReason),
    Reject(Violation),
}

/// Checks members in archive order and remembers the links they create.
pub(crate) struct Guard<'f> {
    rules: Rules<'f>,
    symlinks: HashSet<String>,
    files: HashSet<String>,
}

impl<'f> Guard<'f> {
    /// Creates the checker with the rules.
    pub(crate) fn new(rules: Rules<'f>) -> Self {
        Self {
            rules,
            symlinks: HashSet::new(),
            files: HashSet::new(),
        }
    }

    /// Whether `dest` is a regular file accepted so far and not replaced
    /// by a later member.
    pub(crate) fn is_file(&self, dest: &str) -> bool {
        self.files.contains(dest)
    }

    /// Checks the member and returns the verdict.
    pub(crate) fn check(&mut self, member: &Member) -> Verdict {
        if self.rules.only.is_some_and(|only| !only(&member.path)) {
            return Verdict::Skip(SkipReason::NotSelected);
        }
        if member.kind == MemberKind::Other {
            return Verdict::Skip(SkipReason::Special);
        }
        if !member.name_is_exact() || member.path.is_empty() {
            return Verdict::Reject(Violation::InvalidName);
        }
        let parts = match components(&member.path) {
            Ok(parts) if parts.is_empty() => return Verdict::Skip(SkipReason::Root),
            Ok(parts) => parts,
            Err(violation) => return self.waive(member, violation),
        };
        let Some(kept) = parts
            .get(self.rules.strip_components..)
            .filter(|kept| !kept.is_empty())
        else {
            return Verdict::Skip(SkipReason::Stripped);
        };
        let dest = kept.join("/");
        if self.passes_through_link(kept) {
            return self.waive(member, Violation::ThroughLink);
        }
        let mut hard_link_to = None;
        match member.kind {
            MemberKind::Symlink => {
                if let Err(violation) = check_symlink(kept, member.link_target.as_deref()) {
                    return self.waive(member, violation);
                }
            }
            MemberKind::HardLink => match self.hard_link_target(member.link_target.as_deref()) {
                Ok(target) => hard_link_to = Some(target),
                Err(violation) => return self.waive(member, violation),
            },
            MemberKind::File | MemberKind::Directory | MemberKind::Other => {}
        }
        self.record(member.kind, kept, &dest);
        Verdict::Extract {
            dest,
            hard_link_to,
            waived: None,
        }
    }

    /// Reports whether the path passes through a symbolic link.
    fn passes_through_link(&self, parts: &[&str]) -> bool {
        (1..parts.len()).any(|end| {
            parts
                .get(..end)
                .is_some_and(|prefix| self.symlinks.contains(&alias_key(prefix)))
        })
    }

    /// Returns the checked target of a hard link or the violation.
    fn hard_link_target(&self, target: Option<&str>) -> Result<String, Violation> {
        let target = target.filter(|target| !target.is_empty());
        let parts = target
            .map(components)
            .ok_or(Violation::InvalidName)?
            .map_err(|_| Violation::HardLinkOutside)?;
        let kept = parts
            .get(self.rules.strip_components..)
            .filter(|kept| !kept.is_empty())
            .ok_or(Violation::HardLinkOutside)?;
        let dest = kept.join("/");
        if self.files.contains(&dest) {
            Ok(dest)
        } else {
            Err(Violation::HardLinkOutside)
        }
    }

    /// Records the member at the destination for later checks.
    fn record(&mut self, kind: MemberKind, parts: &[&str], dest: &str) {
        self.files.remove(dest);
        match kind {
            MemberKind::File | MemberKind::HardLink => {
                self.files.insert(dest.to_owned());
            }
            MemberKind::Symlink => {
                self.symlinks.insert(alias_key(parts));
            }
            MemberKind::Directory | MemberKind::Other => {}
        }
    }

    /// Rejects the member, or with `allow_outside` extracts it at the path
    /// as stored, without `.` and empty components.
    fn waive(&mut self, member: &Member, violation: Violation) -> Verdict {
        if !self.rules.allow_outside || !violation.is_waivable() {
            return Verdict::Reject(violation);
        }
        let absolute = member.path.starts_with('/');
        let parts: Vec<&str> = member
            .path
            .split('/')
            .filter(|part| !part.is_empty() && *part != ".")
            .collect();
        let Some(kept) = parts
            .get(self.rules.strip_components..)
            .filter(|kept| !kept.is_empty())
        else {
            return Verdict::Skip(SkipReason::Stripped);
        };
        let joined = kept.join("/");
        let dest = if absolute {
            format!("/{joined}")
        } else {
            joined
        };
        let hard_link_to = (member.kind == MemberKind::HardLink)
            .then(|| member.link_target.clone())
            .flatten();
        self.record(member.kind, kept, &dest);
        Verdict::Extract {
            dest,
            hard_link_to,
            waived: Some(violation),
        }
    }
}

/// Resolves the target of a symbolic link at `link` (destination
/// components) lexically.
///
/// A target may climb with leading `..` components and then descend; a
/// `..` after a descending component is rejected because the component may
/// be a link whose physical parent differs from its lexical parent.
fn check_symlink(link: &[&str], target: Option<&str>) -> Result<(), Violation> {
    let target = target
        .filter(|target| !target.is_empty() && !target.contains('\0'))
        .ok_or(Violation::InvalidName)?;
    if target.starts_with('/') || target.contains('\\') || has_drive_letter(target) {
        return Err(Violation::LinkOutside);
    }
    let mut depth = link.len().saturating_sub(1);
    let mut descended = false;
    for part in target
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
    {
        if is_parent(part) {
            if descended || depth == 0 {
                return Err(Violation::LinkOutside);
            }
            depth -= 1;
        } else {
            descended = true;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/safety.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
