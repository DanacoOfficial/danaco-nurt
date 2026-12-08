// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::protect
// Responsibility:   Protected paths: the directories that no command changes as a whole.
// Dependencies:     serde_json
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Protected paths: the directories that no command changes as a whole.
//!
//! One list serves every command that removes, moves or overwrites a path
//! (`remove`, `erase`, `move`, `rename`, `copy`) and the correction
//! of `rm`. A protected path is refused in the plan with `E_INVALID_VALUE`,
//! whose `problem` names the check; nothing is changed. `approve: true` and
//! `privilege: elevated` do not lift the refusal, and the error carries no
//! `fix` and no next step, because no program that repeats the target is
//! accepted.
//!
//! | `problem` | Protected path |
//! |---|---|
//! | `root` | the root of a file system: `/`, and the root of every drive on Windows |
//! | `home` | the home directory of the account and every parent of it; the home directory of any account (`/root`, `/home/NAME`, `/Users/NAME`, `C:\Users\NAME`) |
//! | `system_path` | a system directory (below) and its direct children where it only holds system directories |
//! | `journal` | the state directory of the product, every parent of it, what lies in it, and a directory named like a journal (`.nurt`, `.nurt.trash`, `nurt.log`, `nurt.trash`, `.nurt-rescue`) |
//! | `mount_point` | the root of a mount (checked by the command, which sees the file system) |
//!
//! System directories: on Unix `/bin /boot /dev /etc /lib /lib32 /lib64
//! /libx32 /opt /proc /root /run /sbin /srv /sys /usr /var /home /mnt /media
//! /snap`; on macOS also `/System /Library /Applications /Users /private
//! /Volumes`; on Windows `C:\Windows`, `C:\Program Files`, `C:\Program Files
//! (x86)`, `C:\ProgramData` and `C:\Users`. The direct children of `/usr`,
//! `/var`, `/mnt`, `/media`, `/snap`, `/home`, `/System`, `/Library`,
//! `/private`, `/Volumes`, `/Users`, `C:\Windows` and `C:\Users` are
//! protected as well.
//!
//! A file inside a system directory (`/etc/hosts`) is not protected here: it
//! follows the ordinary rules of the approval.

use serde_json::json;

use crate::env::Os;
use crate::error::{Error, ErrorCode};

/// Names of the directories of the journal of the product.
const JOURNAL_NAMES: [&str; 6] = [
    ".nurt",
    ".nurt.noindex",
    ".nurt.trash",
    "nurt.log",
    "nurt.trash",
    ".nurt-rescue",
];

/// System directories of Unix systems (first component).
const UNIX_SYSTEM: &[&str] = &[
    "bin", "boot", "dev", "etc", "lib", "lib32", "lib64", "libx32", "opt", "proc", "root", "run",
    "sbin", "srv", "sys", "usr", "var", "home", "mnt", "media", "snap",
];

/// Unix directories whose direct children are protected.
const UNIX_CHILDREN: &[&str] = &["usr", "var", "mnt", "media", "snap", "home"];

/// System directories that macOS adds to the Unix ones.
const MACOS_SYSTEM: &[&str] = &[
    "system",
    "library",
    "applications",
    "users",
    "private",
    "volumes",
];

/// macOS directories whose direct children are protected.
const MACOS_CHILDREN: &[&str] = &["system", "library", "private", "volumes", "users"];

/// Directories of the system drive of Windows.
const WINDOWS_SYSTEM: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "users",
];

/// Windows directories whose direct children are protected.
const WINDOWS_CHILDREN: &[&str] = &["windows", "users"];

/// Directories whose direct children are home directories.
const HOME_PARENTS: &[&str] = &["home", "users"];

/// What the check knows about the host.
#[derive(Debug, Clone, Copy, Default)]
pub struct Facts<'a> {
    /// The operating system of the host. `None` applies the lists of every
    /// system and compares names without regard to case, which is what a
    /// check without a host (the correction of a shell command) uses.
    pub os: Option<Os>,
    /// Home directory of the account.
    pub home: Option<&'a str>,
    /// State directory of the product.
    pub state_dir: Option<&'a str>,
}

/// Why a path is protected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Protection {
    /// The check that refused the path, the `problem` of the error.
    pub problem: &'static str,
    /// The reason as a phrase that follows the path.
    pub why: &'static str,
}

impl Protection {
    /// The root of a mount.
    pub const MOUNT_POINT: Self = Self {
        problem: "mount_point",
        why: "is a mount point",
    };

    /// The root of a file system.
    pub const ROOT: Self = Self {
        problem: "root",
        why: "is the root of a file system",
    };

    /// The home directory of an account.
    pub const HOME: Self = Self {
        problem: "home",
        why: "is the home directory of an account or one of its parents",
    };

    const SYSTEM: Self = Self {
        problem: "system_path",
        why: "is a system directory",
    };

    const JOURNAL: Self = Self {
        problem: "journal",
        why: "is, holds or lies in a trash directory of the product",
    };

    /// The error `E_INVALID_VALUE` of a refused `path`. It has no `fix` and
    /// no next step: the target is not accepted in any form.
    #[must_use]
    pub fn error(&self, path: &str) -> Error {
        Error::new(
            ErrorCode::InvalidValue,
            format!(
                "`{path}` {}: the command refuses it, and `approve` and `privilege` do not lift the refusal; nothing was changed",
                self.why
            ),
        )
        .with_problem(self.problem)
        .with_found(path)
        .with_detail("path", json!(path))
    }
}

/// A path in canonical form: the drive letter and the components.
struct Canon {
    drive: Option<char>,
    parts: Vec<String>,
}

impl Canon {
    /// Reads `/` and `\` as separators, drops `.` and empty components,
    /// applies `..` and reads a leading `X:` as the drive.
    fn of(path: &str) -> Self {
        let text = path.replace('\\', "/");
        let mut chars = text.chars();
        let drive = match (chars.next(), chars.next()) {
            (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => {
                Some(letter.to_ascii_uppercase())
            }
            _ => None,
        };
        let rest = if drive.is_some() {
            &text[2..]
        } else {
            &text[..]
        };
        let mut parts: Vec<String> = Vec::new();
        for part in rest.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                other => parts.push(other.to_owned()),
            }
        }
        Self { drive, parts }
    }

    /// Whether `self` equals `other` or is a parent of it.
    fn encloses(&self, other: &Self, fold: bool) -> bool {
        self.drive == other.drive
            && self.parts.len() <= other.parts.len()
            && self
                .parts
                .iter()
                .zip(&other.parts)
                .all(|(left, right)| same(left, right, fold))
    }
}

fn same(left: &str, right: &str, fold: bool) -> bool {
    if fold {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}

fn listed(list: &[&str], name: &str, fold: bool) -> bool {
    list.iter().any(|entry| same(entry, name, fold))
}

/// The protection of `path`, or `None` when the path may be changed as the
/// ordinary rules of the approval allow.
///
/// The path is read lexically: nothing is looked up in the file system, and a
/// link is not followed.
///
/// # Examples
///
/// ```
/// use nurt_contracts::protect::{Facts, protection};
///
/// let facts = Facts::default();
/// assert_eq!(protection(&facts, "/").map(|found| found.problem), Some("root"));
/// assert_eq!(protection(&facts, "/etc").map(|found| found.problem), Some("system_path"));
/// assert!(protection(&facts, "/etc/hosts").is_none());
/// ```
#[must_use]
pub fn protection(facts: &Facts<'_>, path: &str) -> Option<Protection> {
    let canon = Canon::of(path);
    if canon.drive.is_none() && !path.starts_with(['/', '\\']) {
        return None;
    }
    let fold = facts.os != Some(Os::Linux);
    if canon.parts.is_empty() {
        return Some(Protection::ROOT);
    }
    if let Some(home) = facts.home {
        let home = Canon::of(home);
        if !home.parts.is_empty() && canon.encloses(&home, fold) {
            return Some(Protection::HOME);
        }
    }
    system(facts.os, &canon, fold).or_else(|| journal(facts, &canon, fold))
}

/// The system directory that `canon` is, or the direct child of one.
fn system(os: Option<Os>, canon: &Canon, fold: bool) -> Option<Protection> {
    let name = canon.parts.first()?.as_str();
    let unix = canon.drive.is_none() && matches!(os, None | Some(Os::Linux | Os::Macos));
    let macos = canon.drive.is_none() && matches!(os, None | Some(Os::Macos));
    let windows = canon.drive == Some('C') && matches!(os, None | Some(Os::Windows));
    let top = (unix && listed(UNIX_SYSTEM, name, fold))
        || (macos && listed(MACOS_SYSTEM, name, fold))
        || (windows && listed(WINDOWS_SYSTEM, name, fold));
    let parent = (unix && listed(UNIX_CHILDREN, name, fold))
        || (macos && listed(MACOS_CHILDREN, name, fold))
        || (windows && listed(WINDOWS_CHILDREN, name, fold));
    let account_home = listed(HOME_PARENTS, name, fold);
    match canon.parts.len() {
        1 if top && name.eq_ignore_ascii_case("root") => Some(Protection::HOME),
        1 if top => Some(Protection::SYSTEM),
        2 if parent && account_home => Some(Protection::HOME),
        2 if parent => Some(Protection::SYSTEM),
        _ => None,
    }
}

/// Whether `name` is the name of a trash directory of the product (`.nurt`,
/// `.nurt.trash`, `nurt.trash` and the others). A change tracker never enters
/// such a directory and never reports what changes in it: the changes there
/// are the trash of the operation itself.
#[must_use]
pub fn is_trash_name(name: &str) -> bool {
    JOURNAL_NAMES
        .iter()
        .any(|known| known.eq_ignore_ascii_case(name))
}

/// The state directory of the product, a parent of it, what lies in it, and a
/// directory named like a journal.
fn journal(facts: &Facts<'_>, canon: &Canon, fold: bool) -> Option<Protection> {
    if let Some(state) = facts.state_dir {
        let state = Canon::of(state);
        if !state.parts.is_empty() && (canon.encloses(&state, fold) || state.encloses(canon, fold))
        {
            return Some(Protection::JOURNAL);
        }
    }
    canon
        .parts
        .iter()
        .any(|part| JOURNAL_NAMES.iter().any(|name| same(name, part, fold)))
        .then_some(Protection::JOURNAL)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(os: Option<Os>, home: Option<&str>, path: &str) -> Option<&'static str> {
        let facts = Facts {
            os,
            home,
            state_dir: Some("/data/state/nurt"),
        };
        protection(&facts, path).map(|found| found.problem)
    }

    #[test]
    fn trash_names_are_recognised_regardless_of_case() {
        for name in [
            ".nurt",
            ".nurt.trash",
            "nurt.trash",
            "NURT.TRASH",
            ".nurt-rescue",
        ] {
            assert!(is_trash_name(name), "{name}");
        }
        for name in ["", "nurt", "trash", ".nurt.trashed", "src"] {
            assert!(!is_trash_name(name), "{name}");
        }
    }

    #[test]
    fn roots_of_every_system_are_protected() {
        for path in ["/", "//", "/.", "/etc/..", "C:/", "C:\\", "d:", "D:\\."] {
            assert_eq!(problem(None, None, path), Some("root"), "{path}");
        }
    }

    #[test]
    fn unix_system_directories_and_their_container_children() {
        for path in [
            "/bin",
            "/boot",
            "/dev",
            "/etc",
            "/lib",
            "/lib32",
            "/lib64",
            "/libx32",
            "/opt",
            "/proc",
            "/run",
            "/sbin",
            "/srv",
            "/sys",
            "/usr",
            "/var",
            "/mnt",
            "/media",
            "/snap",
            "/home",
            "/etc/",
            "/etc/.",
            "/usr/../etc",
            "/usr/lib",
            "/var/lib",
            "/mnt/disk",
            "/snap/core",
        ] {
            assert_eq!(
                problem(Some(Os::Linux), None, path),
                Some("system_path"),
                "{path}"
            );
        }
        for path in ["/root", "/root/", "/home/alice"] {
            assert_eq!(problem(Some(Os::Linux), None, path), Some("home"), "{path}");
        }
        for path in [
            "/etc/hosts",
            "/etc/ssh/sshd_config",
            "/opt/app",
            "/srv/site",
            "/usr/lib/x/y",
            "/home/alice/notes.txt",
            "/data/etc",
            "/ETC",
            "/root/notes.txt",
        ] {
            assert_eq!(problem(Some(Os::Linux), None, path), None, "{path}");
        }
    }

    #[test]
    fn macos_lists() {
        for path in [
            "/System",
            "/Library",
            "/Applications",
            "/private",
            "/Volumes",
            "/library/caches",
            "/Volumes/Disk",
            "/Users",
        ] {
            assert_eq!(
                problem(Some(Os::Macos), None, path),
                Some("system_path"),
                "{path}"
            );
        }
        assert_eq!(problem(Some(Os::Macos), None, "/Users/alice"), Some("home"));
        assert_eq!(
            problem(Some(Os::Macos), None, "/Applications/App.app"),
            None
        );
    }

    #[test]
    fn windows_lists() {
        for path in [
            "C:/Windows",
            "c:\\windows\\System32",
            "C:/Program Files",
            "C:/Program Files (x86)",
            "C:/ProgramData",
            "C:/Users",
        ] {
            assert_eq!(
                problem(Some(Os::Windows), None, path),
                Some("system_path"),
                "{path}"
            );
        }
        assert_eq!(
            problem(Some(Os::Windows), None, "C:/Users/alice"),
            Some("home")
        );
        assert_eq!(
            problem(Some(Os::Windows), None, "C:/Windows/notepad.exe/x"),
            None
        );
        assert_eq!(
            problem(Some(Os::Windows), None, "C:/Program Files/App"),
            None
        );
        assert_eq!(problem(Some(Os::Windows), None, "D:/Windows"), None);
        assert_eq!(problem(Some(Os::Windows), None, "/etc"), None);
    }

    #[test]
    fn the_home_directory_and_its_parents_are_protected_but_not_what_is_in_it() {
        let home = Some("/data/accounts/alice");
        for path in [
            "/data/accounts/alice",
            "/data/accounts",
            "/data",
            "/data/accounts/alice/",
        ] {
            assert_eq!(problem(Some(Os::Linux), home, path), Some("home"), "{path}");
        }
        for path in [
            "/data/accounts/alice/notes.txt",
            "/data/accounts/bob",
            "/data/other",
        ] {
            assert_eq!(problem(Some(Os::Linux), home, path), None, "{path}");
        }
    }

    #[test]
    fn the_journal_is_protected_wherever_it_lies() {
        for path in [
            "/data/state/nurt",
            "/data/state",
            "/data/state/nurt/x",
            "/work/project/nurt.log",
            "/work/project/.nurt-rescue/x",
        ] {
            assert_eq!(
                problem(Some(Os::Linux), None, path),
                Some("journal"),
                "{path}"
            );
        }
    }

    #[test]
    fn the_error_names_the_path_and_the_check_and_offers_no_fix() {
        let error = protection(&Facts::default(), "/etc").unwrap().error("/etc");
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        assert_eq!(error.problem.as_deref(), Some("system_path"));
        assert_eq!(error.found.as_deref(), Some("/etc"));
        assert!(error.fix.is_empty());
        assert!(error.next_steps.is_empty());
        assert!(error.message.contains("`/etc`"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
