// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::track::attribution::etw
// Responsibility:   Reading of the events of the file system and of the processes from the text of a trace of Windows.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading of the events of the file system and of the processes from the text
//! of a trace of Windows.
//!
//! `tracerpt` writes a trace as CSV: nineteen columns that every event has
//! (the name of the provider, the type, the number of the event, the process
//! that made it in column 9 as a hexadecimal number, and others), then the
//! data of the event. The events of `Microsoft-Windows-Kernel-File` that name
//! a file end with its path in the form of a device
//! (`\Device\HarddiskVolume3\dir\a.txt`); the event 1 of
//! `Microsoft-Windows-Kernel-Process` gives the new process (column 19) and
//! its parent (column 22).

use std::collections::HashMap;

/// Name of the provider of the events of the file system.
const FILE_PROVIDER: &str = "Microsoft-Windows-Kernel-File";

/// Name of the provider of the events of the processes.
const PROCESS_PROVIDER: &str = "Microsoft-Windows-Kernel-Process";

/// Prefix of the path of a file in the events of the file system.
const DEVICE_PREFIX: &str = "\\Device\\";

/// Column of the process that made the event.
const PID_COLUMN: usize = 9;

/// Number of the columns that every event has.
const COMMON_COLUMNS: usize = 19;

/// Number of the event that starts a process.
const PROCESS_START: u32 = 1;

/// What a trace says: the files that processes opened (process and path of
/// a device) and the parent of each process that started.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Trace {
    /// Process and path, in the form of a device, of each event of a file.
    pub(super) files: Vec<(u32, String)>,
    /// Parent of each process that started during the trace.
    pub(super) parents: HashMap<u32, u32>,
}

/// Splits a row of the CSV into fields: a field in double quotes may hold
/// commas, and the spaces around a field are not part of it.
pub(super) fn split_row(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for character in line.chars() {
        match character {
            '"' => quoted = !quoted,
            ',' if !quoted => {
                fields.push(current.trim().to_owned());
                current.clear();
            }
            other => current.push(other),
        }
    }
    fields.push(current.trim().to_owned());
    fields
}

/// Number written in decimal or, with the prefix `0x`, in hexadecimal.
fn number(text: &str) -> Option<u32> {
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// Reads the text of the CSV of a trace; a row that is not an event of the two
/// providers, or lacks the columns, is skipped.
pub(super) fn parse(text: &str) -> Trace {
    let mut trace = Trace::default();
    for line in text.lines() {
        let fields = split_row(line);
        if fields.len() <= COMMON_COLUMNS {
            continue;
        }
        let Some(provider) = fields.first() else {
            continue;
        };
        let Some(id) = fields.get(2).and_then(|text| number(text)) else {
            continue;
        };
        if provider == FILE_PROVIDER {
            let path = fields.last().filter(|last| last.starts_with(DEVICE_PREFIX));
            let pid = fields.get(PID_COLUMN).and_then(|text| number(text));
            if let (Some(path), Some(pid)) = (path, pid) {
                trace.files.push((pid, path.clone()));
            }
        } else if provider == PROCESS_PROVIDER && id == PROCESS_START {
            let child = fields.get(COMMON_COLUMNS).and_then(|text| number(text));
            let parent = fields.get(COMMON_COLUMNS + 3).and_then(|text| number(text));
            if let (Some(child), Some(parent)) = (child, parent) {
                trace.parents.insert(child, parent);
            }
        }
    }
    trace
}

/// The path of a drive for a path of a device: the first of `devices` (the
/// device and the drive, such as `\Device\HarddiskVolume3` and `C:`) that
/// begins the path, compared without regard to case; `None` when no drive
/// has the device.
pub(super) fn drive_path(path: &str, devices: &[(String, String)]) -> Option<String> {
    devices.iter().find_map(|(device, drive)| {
        let head = path.get(..device.len())?;
        let rest = path.get(device.len()..)?;
        (head.eq_ignore_ascii_case(device) && (rest.is_empty() || rest.starts_with('\\')))
            .then(|| format!("{drive}{rest}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rows of a real trace of the two providers, shortened where the data of
    /// the event is not read.
    const SAMPLE: &str = concat!(
        "  Event Name,       Type,     Event ID,    Version,    Channel,      Level,     Opcode,       Task,            Keyword,        PID,        TID,     Processor Number,  Instance ID,   Parent Instance ID,                              Activity ID,                      Related Activity ID,           Clock-Time, Kernel(ms),   User(ms), User Data\n",
        "Microsoft-Windows-Kernel-File ,      Info ,           10,          0,         16,          4,          0,         10, 0x0000000000000010, 0x00002114, 0x00003048,                   14,             ,                     ,   {00000000-0000-0000-0000-000000000000},                                         ,   134413482589711400,         75,         90, 0xFFFFAB89BC961180, \"\\Device\\HarddiskVolume3\\praca\\etw\\watched\\a.txt\"\n",
        "Microsoft-Windows-Kernel-File ,      Info ,           30,          1,         16,          4,          0,         30, 0x0000000000001000, 0x00000E64, 0x00002E4C,                   10,             ,                     ,   {00000000-0000-0000-0000-000000000000},                                         ,   134413482592299537,        225,        270, 0xFFFF8388077490F8, 0xFFFF83880A13D2F0,    11852, 0x3400060, 0x0, 0x2, \"\\Device\\HarddiskVolume3\\praca\\etw\\watched\\b, c.txt\"\n",
        "Microsoft-Windows-Kernel-File ,      Info ,           12,          0,         16,          4,          0,         12, 0x0000000000000080, 0x00000E64, 0x00002E4C,                   10,             ,                     ,   {00000000-0000-0000-0000-000000000000},                                         ,   134413482592299600,        225,        270, 0x1, 0x2, 7, 0x3, 0x0, 0x2, \"\"\n",
        "Microsoft-Windows-Kernel-Process ,     Start ,            1,          4,         16,          4,          1,          1, 0x0000000000000010, 0x00002B18, 0x00002AAC,                    9,             ,                     ,   {00000000-0000-0000-0000-000000000000},                                         ,   134413482936516384,         45,        105,    13068,              298, \"2026-12-10T03:51:33.651566300Z\",    11032,              202,        0,        0,        1,        1, \"S-1-16-16384\", \"\\Device\\HarddiskVolume3\\Windows\\UUS\\amd64\\wuaucltcore.exe\", 0x39260, 0xCC5A92DF, \"\", \"\", \"HSP\"\n",
        "Microsoft-Windows-Kernel-Process ,      Stop ,            2,          2,         16,          4,          2,          2, 0x0000000000000010, 0x00002EC0, 0x00002DC4,                   30,             ,                     ,   {00000000-0000-0000-0000-000000000000},                                         ,   134413482930321057,         30,          0,    11968,              297, \"2026-12-10T03:51:32.899644000Z\", \"2026-12-10T03:51:33.031578600Z\",        0,        1,      103,          1888256,          2416640,        331120923,        0,        2,        0,        8,        0, \"logman.exe\"\n",
    );

    /// The processes and the paths of the events of the files are read; a path
    /// with a comma stays one field, an event without a path and the end of a
    /// process are left out.
    #[test]
    fn the_events_of_files_and_processes_are_read_from_the_rows() {
        let trace = parse(SAMPLE);
        assert_eq!(
            trace.files,
            [
                (
                    0x2114,
                    "\\Device\\HarddiskVolume3\\praca\\etw\\watched\\a.txt".to_owned()
                ),
                (
                    0x0E64,
                    "\\Device\\HarddiskVolume3\\praca\\etw\\watched\\b, c.txt".to_owned()
                ),
            ]
        );
        assert_eq!(trace.parents.get(&13068), Some(&11032));
        assert_eq!(trace.parents.len(), 1);
    }

    /// A row with fewer columns than every event has is skipped.
    #[test]
    fn a_short_row_is_skipped() {
        assert_eq!(parse("a, b, c\n\n"), Trace::default());
    }

    /// The device of a volume is replaced by its drive, whatever the case, and
    /// a device that only begins like another one does not match.
    #[test]
    fn a_device_path_becomes_the_path_of_its_drive() {
        let devices = vec![
            ("\\Device\\HarddiskVolume3".to_owned(), "C:".to_owned()),
            ("\\Device\\HarddiskVolume1".to_owned(), "D:".to_owned()),
        ];
        assert_eq!(
            drive_path("\\Device\\harddiskvolume3\\praca\\a.txt", &devices),
            Some("C:\\praca\\a.txt".to_owned())
        );
        assert_eq!(
            drive_path("\\Device\\HarddiskVolume30\\a.txt", &devices),
            None
        );
        assert_eq!(drive_path("\\Device\\Other\\a.txt", &devices), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
