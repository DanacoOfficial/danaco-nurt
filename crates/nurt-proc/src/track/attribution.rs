// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::attribution
// Responsibility:   Attribution of the changes of a watched directory to the processes that made them.
// Dependencies:     libc
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Attribution of the changes of a watched directory to the processes that
//! made them.
//!
//! The change tracker compares the watched directories before and after a
//! run, so a file that a process outside the run writes in the meantime
//! (a build started elsewhere) looks like a change of the run. On Linux the
//! tracker asks the kernel (fanotify) for the process that wrote each file
//! while the run lasts, and leaves out a change that only processes outside
//! the process tree of Nurt wrote. The kernel reports the process only to a
//! listener with the capability `CAP_SYS_ADMIN`. On Windows the same is done
//! with a trace of the events of the file system (ETW, `logman` and
//! `tracerpt`, which need the administrator), and on macOS with `fs_usage`
//! (which needs `root`). Without the right, and on the other systems, no
//! attribution is made and the tracker keeps every change that the
//! comparison finds; a write by a process whose place in the tree is not
//! known is kept as a change of the run.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Deepest chain of parents that is followed to find the process tree.
const MAX_DEPTH: usize = 64;

/// Paths written during a run by the processes of the tree of Nurt (`own`)
/// and by other processes (`foreign`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Writers {
    /// Paths written by a process of the tree of Nurt, or by a process that
    /// ended before its parent could be read.
    pub(super) own: BTreeSet<PathBuf>,
    /// Paths written by a process outside the tree of Nurt.
    pub(super) foreign: BTreeSet<PathBuf>,
}

impl Writers {
    /// Whether only processes outside the tree of Nurt wrote `path`, so that
    /// a change of `path` is not a change of the run.
    pub(super) fn only_foreign(&self, path: &Path) -> bool {
        let key = key(path);
        self.foreign.contains(&key) && !self.own.contains(&key)
    }

    /// Records a write of `path` by the process of the tree of Nurt (`own`)
    /// or by another one.
    pub(super) fn add(&mut self, path: &Path, own: bool) {
        let key = key(path);
        if own {
            self.own.insert(key);
        } else {
            self.foreign.insert(key);
        }
    }
}

/// The form of a path under which writes are compared: the path itself, and
/// on Windows its lower case, because the file system does not tell the case
/// apart.
pub(super) fn key(path: &Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path.to_path_buf()
    }
}

/// The writers of the paths below `roots` found in `events` (process and
/// path): a process of the tree of `root`, given by the chain of parents
/// `parent`, is `own`, and so is a process whose place in the tree is not
/// known, so that a change that cannot be told apart stays a change of the
/// run.
pub(super) fn collect(
    events: &[(u32, PathBuf)],
    roots: &[PathBuf],
    root: u32,
    parent: &dyn Fn(u32) -> Option<u32>,
) -> Writers {
    let kept: Vec<PathBuf> = roots.iter().map(|base| key(base)).collect();
    let mut known: HashMap<u32, bool> = HashMap::new();
    let mut writers = Writers::default();
    for (pid, path) in events {
        if !kept.iter().any(|base| key(path).starts_with(base)) {
            continue;
        }
        let own = *known
            .entry(*pid)
            .or_insert_with(|| descends(*pid, root, parent).unwrap_or(true));
        writers.add(path, own);
    }
    writers
}

/// The parent of a process, from the text of `/proc/<pid>/stat`: the field
/// after the state, which follows the name in parentheses (the name may hold
/// spaces and parentheses, so the last parenthesis ends it).
#[cfg(target_os = "linux")]
pub(super) fn parent_of(stat: &str) -> Option<u32> {
    let rest = stat.rsplit_once(')')?.1;
    rest.split_whitespace().nth(1)?.parse().ok()
}

/// Whether `pid` is `root` or descends from it, found by following the
/// parents given by `parent`; `None` when a process of the chain is gone, so
/// that its place in the tree is not known.
pub(super) fn descends(
    pid: u32,
    root: u32,
    parent: &dyn Fn(u32) -> Option<u32>,
) -> Option<bool> {
    let mut current = pid;
    for _ in 0..MAX_DEPTH {
        if current == root {
            return Some(true);
        }
        if current <= 1 {
            return Some(false);
        }
        current = parent(current)?;
    }
    Some(false)
}

#[cfg(target_os = "linux")]
pub(super) use self::linux::Watch;
#[cfg(target_os = "macos")]
pub(super) use self::macos::Watch;
#[cfg(windows)]
pub(super) use self::windows::Watch;

/// The watcher on the systems without attribution: it never starts.
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub(super) use self::other::Watch;

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod other {
    use std::path::PathBuf;

    use super::Writers;

    /// Watcher that is never created.
    #[derive(Debug)]
    pub(in super::super) struct Watch;

    impl Watch {
        /// No attribution is available: `None`.
        pub(in super::super) fn start(_roots: &[PathBuf]) -> Option<Self> {
            None
        }

        /// The writers found; none.
        pub(in super::super) fn finish(self) -> Writers {
            Writers::default()
        }
    }
}

#[cfg(target_os = "linux")]
mod linux;

#[cfg(any(windows, test))]
mod etw;
#[cfg(any(target_os = "macos", test))]
mod fs_usage;
#[cfg(any(target_os = "macos", test))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(test)]
mod tests {
    use super::*;

    /// A chain of parents given as a table.
    fn chain(pid: u32) -> Option<u32> {
        match pid {
            30 => Some(20),
            20 => Some(10),
            10 => Some(1),
            _ => None,
        }
    }

    /// The parent is the field after the state, also for a name with spaces
    /// and parentheses.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_parent_is_read_after_the_last_parenthesis() {
        assert_eq!(parent_of("42 (nurt) S 7 42 42 0"), Some(7));
        assert_eq!(parent_of("42 (a) b (c d) R 9 42"), Some(9));
        assert_eq!(parent_of("garbage"), None);
    }

    /// A process descends from the root when the chain of parents reaches it.
    #[test]
    fn a_process_descends_from_its_ancestor_only() {
        assert_eq!(descends(30, 10, &chain), Some(true));
        assert_eq!(descends(10, 10, &chain), Some(true));
        assert_eq!(descends(30, 99, &chain), Some(false));
        assert_eq!(descends(77, 10, &chain), None);
    }

    /// A path written only by foreign processes is not a change of the run;
    /// a path that the run also wrote is.
    #[test]
    fn a_path_of_foreign_writers_only_is_left_out() {
        let mut writers = Writers::default();
        writers.foreign.insert(PathBuf::from("/srv/a/gen/x.json"));
        writers.foreign.insert(PathBuf::from("/srv/a/shared.txt"));
        writers.own.insert(PathBuf::from("/srv/a/shared.txt"));
        assert!(writers.only_foreign(Path::new("/srv/a/gen/x.json")));
        assert!(!writers.only_foreign(Path::new("/srv/a/gen")));
        assert!(!writers.only_foreign(Path::new("/srv/a/shared.txt")));
        assert!(!writers.only_foreign(Path::new("/srv/a/other.txt")));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
