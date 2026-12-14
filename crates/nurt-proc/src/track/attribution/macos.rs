// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::attribution::macos
// Responsibility:   Writers of the files of a watched directory on macOS, found with `fs_usage`.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Writers of the files of a watched directory on macOS, found with
//! `fs_usage`.
//!
//! The program `fs_usage` of the system, started as `fs_usage -w -f filesys`,
//! writes a line for each call to the file system with the process that made
//! it. It runs only as `root`; when it ends at once (a user without the right)
//! no watcher is created. The lines are read by a thread; when the watcher is
//! finished the program is ended, and the lines it had written are classified
//! as on the other systems. A line that is lost, or a process whose place in
//! the tree is not known, leaves the change a change of the run.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread::JoinHandle;
use std::time::Duration;

use super::fs_usage::{parse_line, parse_parents};
use super::{Writers, collect};

/// Time that `fs_usage` is given to end by itself, which it does when it has
/// no right to run.
const START_WAIT: Duration = Duration::from_millis(300);

/// Watcher of the writers of the files under the watched directories.
#[derive(Debug)]
pub(in super::super) struct Watch {
    child: Child,
    reader: Option<JoinHandle<Vec<(u32, PathBuf)>>>,
    roots: Vec<PathBuf>,
}

impl Watch {
    /// Starts `fs_usage`; `None` when it cannot be started or ends at once.
    pub(in super::super) fn start(roots: &[PathBuf]) -> Option<Self> {
        let mut child = Command::new("/usr/bin/fs_usage")
            .args(["-w", "-f", "filesys"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        std::thread::sleep(START_WAIT);
        if !matches!(child.try_wait(), Ok(None)) {
            return None;
        }
        let stdout = child.stdout.take()?;
        let kept = roots.to_vec();
        let filter = kept.clone();
        let reader = std::thread::Builder::new()
            .name("nurt-attribution".to_owned())
            .spawn(move || {
                let mut events = Vec::new();
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if let Some((pid, paths)) = parse_line(&line) {
                        events.extend(
                            paths
                                .into_iter()
                                .filter(|path| filter.iter().any(|base| path.starts_with(base)))
                                .map(|path| (pid, path)),
                        );
                    }
                }
                events
            })
            .ok()?;
        Some(Self {
            child,
            reader: Some(reader),
            roots: kept,
        })
    }

    /// Ends `fs_usage` and returns the writers found in the lines it had
    /// written.
    pub(in super::super) fn finish(mut self) -> Writers {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let events = self
            .reader
            .take()
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default();
        let parents = process_parents();
        let parent = |pid: u32| parents.get(&pid).copied();
        collect(&events, &self.roots, std::process::id(), &parent)
    }
}

/// The parent of each process that runs now, from `ps`.
fn process_parents() -> std::collections::HashMap<u32, u32> {
    Command::new("/bin/ps")
        .args(["-axo", "pid=,ppid="])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .map(|output| parse_parents(&String::from_utf8_lossy(&output.stdout)))
        .unwrap_or_default()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
