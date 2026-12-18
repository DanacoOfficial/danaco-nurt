// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_previous_installation.rs
// Responsibility:   Reads the setup log of an earlier installation: its state, its options, damaged files and the entries that a new run keeps.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The setup log of an earlier installation.

use std::path::{Path, PathBuf};

use crate::model::{Layout, Options, Scope};
use crate::payload;
use crate::setup_log::{self, Entry, Record};

/// Tells whether a path is a file of the setup itself in the root: the uninstaller, the icon or
/// the setup log.
pub(super) fn is_setup_file(path: &Path, layout: &Layout) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    path.parent() == Some(layout.root.as_path())
        && matches!(
            name.as_str(),
            "uninstall.exe" | "nurt.ico" | "setup-log.jsonl"
        )
}

/// Paths of the files that a setup log records.
pub(crate) fn written_paths(records: &[Record]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for record in records {
        if let Entry::WriteFiles { dir, files } | Entry::InterpreterNames { dir, files } =
            &record.entry
        {
            for file in files {
                out.push(Path::new(dir).join(&file.path));
            }
        }
    }
    out
}

/// Summary of the installation that a setup log describes, for the maintenance screen.
pub(crate) fn inspect(root: &Path) -> (usize, bool) {
    match setup_log::read(&root.join(setup_log::FILE_NAME)) {
        Ok(records) => (
            records.len().saturating_sub(1),
            setup_log::is_complete(&records),
        ),
        Err(_) => (0, false),
    }
}

/// Options that a setup log recorded for the run that wrote it, for Repair.
pub(crate) fn recorded_options(root: &Path) -> Option<Options> {
    match setup_log::read(&root.join(setup_log::FILE_NAME))
        .ok()?
        .into_iter()
        .next()?
        .entry
    {
        Entry::Begin { options, .. } => Some(options),
        _ => None,
    }
}

/// Options of an installation as the setup log recorded them, or, without a readable setup log,
/// as the files on disk show them: the folder of `nurt.exe` and the scope of the installation,
/// the documentation when `<root>\doc` exists and the interpreter names when
/// `<root>\bin\cmd.exe` exists. An update of an installation whose setup log is missing or has
/// an older format then keeps its choices instead of the defaults of the wizard.
pub(crate) fn installed_options(root: &Path, scope: Scope) -> Options {
    recorded_options(root).unwrap_or_else(|| {
        let named_bin = root.join("bin");
        let bin = if named_bin.join("nurt.exe").is_file() {
            named_bin
        } else {
            root.to_path_buf()
        };
        Options {
            scope,
            dir: bin.display().to_string(),
            docs: root.join("doc").is_dir(),
            interpreters: bin.join("cmd.exe").is_file(),
            ..Options::default()
        }
    })
}

/// Files of an installation whose content differs from the sum in the setup log.
pub(crate) fn damaged_files(root: &Path) -> Vec<String> {
    let Ok(records) = setup_log::read(&root.join(setup_log::FILE_NAME)) else {
        return Vec::new();
    };
    let mut damaged = Vec::new();
    for record in &records {
        if let Entry::WriteFiles { dir, files } = &record.entry {
            for file in files {
                let path = Path::new(dir).join(&file.path);
                match payload::sha256_of_file(&path) {
                    Ok(sum) if sum == file.sha256 => {}
                    _ => damaged.push(path.display().to_string()),
                }
            }
        }
    }
    damaged
}

/// Entries of the setup log of an earlier installation that a later run has to keep: the changes
/// of `PATH`, of the default profile and of the PowerShell profiles stay in place when the run
/// finds them done, and Undo still has to reverse them.
pub(super) fn inheritable(file: &Path) -> Vec<Entry> {
    entries_of(file, |entry| {
        matches!(
            entry,
            Entry::SetPath { .. } | Entry::TerminalDefault { .. } | Entry::PowershellProfile { .. }
        )
    })
}

/// The Start Menu folder and the Windows Terminal fragment folder that an earlier installation
/// created: a run that finds them in place keeps them recorded as created by the setup.
pub(super) fn earlier_folders(file: &Path) -> Vec<PathBuf> {
    entries_of(file, |entry| {
        matches!(
            entry,
            Entry::Shortcuts {
                dir_created: Some(_),
                ..
            } | Entry::TerminalFragment {
                dir_created: true,
                ..
            }
        )
    })
    .into_iter()
    .filter_map(|entry| match entry {
        Entry::Shortcuts { dir_created, .. } => dir_created.map(PathBuf::from),
        Entry::TerminalFragment { path, .. } => Path::new(&path).parent().map(Path::to_path_buf),
        _ => None,
    })
    .collect()
}

/// The folders that an earlier installation created; they stay recorded so that Undo removes them.
pub(super) fn inherited_dirs(file: &Path) -> Vec<Entry> {
    entries_of(file, |entry| matches!(entry, Entry::CreateDirs { .. }))
}

/// Entries of a setup log file that `keep` accepts; an unreadable file gives none.
pub(super) fn entries_of(file: &Path, keep: fn(&Entry) -> bool) -> Vec<Entry> {
    let Ok(records) = setup_log::read(file) else {
        return Vec::new();
    };
    records
        .into_iter()
        .map(|record| record.entry)
        .filter(keep)
        .collect()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
