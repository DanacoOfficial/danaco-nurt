// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::attribution::windows
// Responsibility:   Writers of the files of a watched directory on Windows, found with a trace of the events (ETW).
// Dependencies:     windows_sys
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Writers of the files of a watched directory on Windows, found with a trace
//! of the events (ETW).
//!
//! The programs `logman` and `tracerpt` of the system record and read a trace
//! of the providers `Microsoft-Windows-Kernel-File` (the files that processes
//! open or create) and `Microsoft-Windows-Kernel-Process` (the processes that
//! start). A trace needs the administrator; when `logman` refuses, no watcher
//! is created. The parents of the processes that were already running when
//! the trace started come from a snapshot of the processes, and a process
//! whose place in the tree is not known leaves the change a change of the
//! run.

use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::QueryDosDeviceW;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

use super::etw::{drive_path, parse};
use super::{Writers, collect};

/// Flag of the creation of a process that gives it no console window.
const NO_WINDOW: u32 = 0x0800_0000;

/// Keywords of the provider of the files: the names, the creation of a file
/// and the creation of a new file.
const FILE_KEYWORDS: &str = "0x1410";

/// Keyword of the start of a process.
const PROCESS_KEYWORD: &str = "0x10";

/// Number of the traces started by this process, for their names.
static TRACES: AtomicU32 = AtomicU32::new(0);

/// Watcher of the writers of the files under the watched directories.
#[derive(Debug)]
pub(in super::super) struct Watch {
    name: String,
    log: PathBuf,
    roots: Vec<PathBuf>,
    snapshot: HashMap<u32, u32>,
}

impl Watch {
    /// Starts a trace; `None` when `logman` refuses (without the
    /// administrator) or cannot be started.
    pub(in super::super) fn start(roots: &[PathBuf]) -> Option<Self> {
        let name = format!(
            "nurt-attr-{}-{}",
            std::process::id(),
            TRACES.fetch_add(1, Ordering::SeqCst)
        );
        let log = std::env::temp_dir().join(format!("{name}.etl"));
        let created = program(
            "logman",
            &[
                "create",
                "trace",
                &name,
                "-p",
                "Microsoft-Windows-Kernel-File",
                FILE_KEYWORDS,
                "0xff",
                "-o",
                &log.to_string_lossy(),
                "-ets",
            ],
        );
        let updated = created
            && program(
                "logman",
                &[
                    "update",
                    "trace",
                    &name,
                    "-p",
                    "Microsoft-Windows-Kernel-Process",
                    PROCESS_KEYWORD,
                    "0xff",
                    "-ets",
                ],
            );
        if !updated {
            if created {
                program("logman", &["stop", &name, "-ets"]);
            }
            let _ = std::fs::remove_file(&log);
            return None;
        }
        Some(Self {
            name,
            log,
            roots: roots.iter().map(|root| long_path(root.as_path())).collect(),
            snapshot: running_parents(),
        })
    }

    /// Stops the trace, reads it and returns the writers found.
    pub(in super::super) fn finish(self) -> Writers {
        program("logman", &["stop", &self.name, "-ets"]);
        let dump = self.log.with_extension("csv");
        let report = self.log.with_extension("xml");
        let read = program(
            "tracerpt",
            &[
                &self.log.to_string_lossy(),
                "-o",
                &dump.to_string_lossy(),
                "-of",
                "CSV",
                "-y",
                "-report",
                &report.to_string_lossy(),
            ],
        );
        let text = if read {
            std::fs::read_to_string(&dump).unwrap_or_default()
        } else {
            String::new()
        };
        for file in [&self.log, &dump, &report] {
            let _ = std::fs::remove_file(file);
        }
        let trace = parse(&text);
        let devices = dos_devices();
        let events: Vec<(u32, PathBuf)> = trace
            .files
            .iter()
            .filter_map(|(pid, path)| {
                drive_path(path, &devices).map(|dos| (*pid, PathBuf::from(dos)))
            })
            .collect();
        // A process that ran before the trace and whose parent is gone is the
        // top of its chain: it is not below this process, so the chain ends there.
        let parent = |pid: u32| {
            trace.parents.get(&pid).copied().or_else(|| {
                self.snapshot.get(&pid).map(|up| {
                    if self.snapshot.contains_key(up) {
                        *up
                    } else {
                        0
                    }
                })
            })
        };
        collect(&events, &self.roots, std::process::id(), &parent)
    }
}

/// The directory in the long form of its names, `C:\Users\runneradmin` for
/// `C:\Users\RUNNER~1`, because the trace names the files in that form; a
/// directory that cannot be resolved stays as it is.
fn long_path(root: &Path) -> PathBuf {
    let Ok(resolved) = std::fs::canonicalize(root) else {
        return root.to_path_buf();
    };
    let local = resolved
        .to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .filter(|rest| rest.as_bytes().get(1) == Some(&b':'))
        .map(PathBuf::from);
    local.unwrap_or(resolved)
}

/// Runs a program of the system without a window and says whether it ended
/// with the code 0.
fn program(name: &str, args: &[&str]) -> bool {
    Command::new(name)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(NO_WINDOW)
        .status()
        .is_ok_and(|status| status.success())
}

/// The parent of each process that runs now.
fn running_parents() -> HashMap<u32, u32> {
    let mut parents = HashMap::new();
    // SAFETY: the call takes only integers and returns a handle or an invalid
    // handle.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return parents;
    }
    // SAFETY: the structure is plain data for which the zero value is valid.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(0);
    // SAFETY: `snapshot` is open and `entry` has its size set.
    let mut found = unsafe { Process32FirstW(snapshot, &raw mut entry) };
    while found != 0 {
        parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
        // SAFETY: as above.
        found = unsafe { Process32NextW(snapshot, &raw mut entry) };
    }
    // SAFETY: `snapshot` is open and is closed once.
    unsafe { CloseHandle(snapshot) };
    parents
}

/// The device of each drive, such as `\Device\HarddiskVolume3` for `C:`.
fn dos_devices() -> Vec<(String, String)> {
    let mut devices = Vec::new();
    for letter in 'A'..='Z' {
        let drive = format!("{letter}:");
        let name: Vec<u16> = drive.encode_utf16().chain(std::iter::once(0)).collect();
        let mut target = [0_u16; 1024];
        // SAFETY: `name` is terminated and `target` is writable for the length
        // that is given.
        let length = unsafe {
            QueryDosDeviceW(
                name.as_ptr(),
                target.as_mut_ptr(),
                u32::try_from(target.len()).unwrap_or(0),
            )
        };
        if length == 0 {
            continue;
        }
        let end = target.iter().position(|unit| *unit == 0).unwrap_or(0);
        let device = String::from_utf16_lossy(target.get(..end).unwrap_or_default());
        devices.push((device, drive));
    }
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trace runs only with the right to do it; when it runs, a write of
    /// this process is attributed to the process, and a process that this one
    /// starts is its own.
    #[test]
    fn the_writes_of_this_process_and_of_its_child_are_its_own() {
        let dir = std::env::temp_dir().join(format!("nurt-attr-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let Some(watch) = Watch::start(std::slice::from_ref(&dir)) else {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        };
        std::fs::write(dir.join("a.txt"), b"x").unwrap();
        let child = Command::new("cmd")
            .arg("/c")
            .raw_arg(format!("echo y > \"{}\"", dir.join("b.txt").display()))
            .creation_flags(NO_WINDOW)
            .status()
            .unwrap();
        assert!(child.success());
        let writers = watch.finish();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            writers.own.iter().any(|path| path.ends_with("a.txt")),
            "{writers:?}"
        );
        assert!(
            writers.own.iter().any(|path| path.ends_with("b.txt")),
            "{writers:?}"
        );
        assert!(writers.foreign.is_empty(), "{writers:?}");
    }

    /// The drives of the system have a device.
    #[test]
    fn the_system_drive_has_a_device() {
        let devices = dos_devices();
        assert!(
            devices
                .iter()
                .any(|(device, drive)| drive == "C:" && device.starts_with("\\Device\\"))
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
