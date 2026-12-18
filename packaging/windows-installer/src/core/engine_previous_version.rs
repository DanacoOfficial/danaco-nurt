// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_previous_version.rs
// Responsibility:   The previous version of an installation: an update moves the earlier installation to <root>\backup, so that the root holds exactly the new version, and Restore puts the previous version back.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The previous version of an installation.
//!
//! An update of a root of Nurt alone (the program in a folder `bin`) to another version moves every
//! file and folder of the earlier installation to `<root>\backup` before the new version is
//! placed: the root then holds exactly the files of the new version, nothing of the earlier one
//! stays behind, and the earlier version can be put back. One previous version is kept; the
//! backup of an even earlier version is set aside until the run is committed and removed then.
//! A repair of the same version, a folder shared with other programs (a root that holds anything
//! an installation of Nurt does not put there) and a root without Nurt keep no backup.
//!
//! Restore swaps the two versions: the current one goes to `<root>\backup` and the previous one
//! comes back, so that a second Restore returns to the newer version.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::engine_undo_entry::remove_tree;
use super::{BACKUP_SUFFIX, Install};
use crate::error::{SetupError, SetupResult};
use crate::model::{INTERPRETER_NAMES, LogLine, ProgressEvent, Scope, StageState, Summary, Tone};
use crate::setup_log::{self, Entry};
use crate::{logfile, registry};

/// Folder of the previous version in the root of an installation.
pub(crate) const PREVIOUS_DIR: &str = "backup";

/// Prefix of the folder that holds the backup of an even earlier version until the run is
/// committed.
const DISCARD_PREFIX: &str = ".setup-discard-";

/// Prefix of the folder that holds the current version while Restore puts the previous one back.
const SWAP_PREFIX: &str = ".setup-swap-";

/// Prefix of every folder that a run of the setup works in.
const WORK_PREFIX: &str = ".setup-";

/// Stages of Restore with their share of the progress.
pub(crate) const RESTORE_STAGES: [(&str, f32); 3] =
    [("read", 0.10), ("swap", 0.80), ("register", 0.10)];

/// Tells whether a name of the root belongs to the setup at work and not to an installation: the
/// folder of the previous version, the work folders and the setup log being written.
fn is_work_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == PREVIOUS_DIR
        || lower.starts_with(WORK_PREFIX)
        || lower
            == format!("{}{}", setup_log::FILE_NAME, setup_log::WRITING_SUFFIX).to_ascii_lowercase()
}

/// The names of the files and folders of a root that an installation left, sorted.
pub(crate) fn installed_names(root: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !is_work_name(name))
        .collect();
    names.sort();
    names
}

/// Names that an installation of Nurt puts in its root, in lower case: the folders of the program,
/// the documentation, the completions and the images of the README, the texts, the files of the
/// setup and the setup log of the versions before 0.1.10.
const NURT_NAMES: [&str; 14] = [
    "bin",
    "doc",
    "completions",
    "branding",
    "license",
    "notice",
    "third-party-notices",
    "readme.md",
    "changelog.md",
    "security.md",
    "uninstall.exe",
    "nurt.ico",
    "setup-log.jsonl",
    "setup-journal.jsonl",
];

/// Tells whether a name of the root belongs to an installation of Nurt, also as the backup of a
/// replaced file that an earlier run left.
fn is_nurt_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let base = lower.strip_suffix(BACKUP_SUFFIX).unwrap_or(&lower);
    NURT_NAMES.contains(&base)
}

/// Tells whether a root holds Nurt alone: every file and folder in it is one that an installation
/// of Nurt puts there. A root shared with other programs keeps no previous version, so that no
/// file of another program is ever moved.
pub(crate) fn holds_nurt_alone(root: &Path) -> bool {
    installed_names(root).iter().all(|name| is_nurt_name(name)) && bin_holds_nurt_alone(root)
}

/// Tells whether the folder `bin` of a root holds only `nurt.exe` and the names of the
/// compatibility interpreters, also as backups of replaced files.
fn bin_holds_nurt_alone(root: &Path) -> bool {
    let Ok(entries) = fs::read_dir(root.join("bin")) else {
        return true;
    };
    entries.filter_map(Result::ok).all(|entry| {
        let lower = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let base = lower.strip_suffix(BACKUP_SUFFIX).unwrap_or(&lower);
        base == "nurt.exe"
            || INTERPRETER_NAMES
                .iter()
                .any(|name| name.eq_ignore_ascii_case(base))
    })
}

/// Tells whether a root holds an installation of Nurt: its program or its setup log.
pub(crate) fn holds_installation(root: &Path) -> bool {
    root.join("bin").join("nurt.exe").is_file() || root.join(setup_log::FILE_NAME).is_file()
}

/// The version that the setup log of a folder names; empty when the folder has no readable setup
/// log.
pub(crate) fn version_of(dir: &Path) -> String {
    setup_log::read(&dir.join(setup_log::FILE_NAME))
        .ok()
        .and_then(|records| records.into_iter().next())
        .and_then(|record| match record.entry {
            Entry::Begin { version, .. } => Some(version),
            _ => None,
        })
        .unwrap_or_default()
}

/// The version kept in `<root>\backup` that Restore can put back; `None` when there is no backup
/// with a readable setup log.
pub(crate) fn previous_version(root: &Path) -> Option<String> {
    let version = version_of(&root.join(PREVIOUS_DIR));
    (!version.is_empty()).then_some(version)
}

/// Moves `from` to `to`. A folder that cannot be renamed as a whole, because a running program
/// holds a file in it, is moved file by file; a folder that exists at `to` is merged.
pub(crate) fn move_merge(from: &Path, to: &Path) -> io::Result<()> {
    if fs::symlink_metadata(to).is_err() && fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            move_merge(&entry.path(), &to.join(entry.file_name()))?;
        }
        fs::remove_dir(from)
    } else {
        if fs::symlink_metadata(to).is_ok() {
            fs::remove_file(to)?;
        }
        fs::rename(from, to)
    }
}

/// Moves the named entries of one folder to another; on a failure the entries moved so far go
/// back and the error names the entry that failed.
fn move_all(names: &[String], from: &Path, to: &Path) -> SetupResult<()> {
    for (index, name) in names.iter().enumerate() {
        if let Err(error) = move_merge(&from.join(name), &to.join(name)) {
            for done in names[..=index].iter().rev() {
                if fs::symlink_metadata(to.join(done)).is_ok() {
                    let _ = move_merge(&to.join(done), &from.join(done));
                }
            }
            return Err(SetupError::io(&from.join(name), &error));
        }
    }
    Ok(())
}

/// Removes the folders of earlier runs that set aside a backup and could not remove it.
pub(crate) fn remove_discarded(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.starts_with(DISCARD_PREFIX)
            && let Err(error) = remove_tree(&entry.path())
        {
            logfile::line(&format!(
                "the earlier backup stays until the next run: {error}"
            ));
        }
    }
}

impl Install<'_> {
    /// Tells whether this run keeps the earlier installation as the previous version: a root of Nurt
    /// alone (the program in a folder `bin`, nothing of other programs in the root) that holds an
    /// installation of another version, or of an unknown one.
    pub(super) fn keeps_previous(&self) -> bool {
        let root = &self.layout.root;
        self.layout.dedicated
            && holds_installation(root)
            && holds_nurt_alone(root)
            && version_of(root) != self.env.version
    }

    /// Moves the earlier installation to `<root>\backup`: the setup log being written is opened and
    /// the entry is written first, the backup of an even earlier version is set aside until the
    /// commit, and the rollback moves everything back.
    pub(super) fn keep_previous(&mut self) -> SetupResult<()> {
        let root = self.layout.root.clone();
        let names = installed_names(&root);
        let backup = root.join(PREVIOUS_DIR);
        let version = version_of(&root);
        let discarded = backup
            .exists()
            .then(|| root.join(format!("{DISCARD_PREFIX}{}", std::process::id())));
        let writing = setup_log::writing_path(&root);
        self.setup_log
            .attach(&writing)
            .map_err(|error| SetupError::io(&writing, &error))?;
        self.log
            .push(LogLine::command("backup", &backup.display().to_string()));
        self.setup_log.push(Entry::KeepPrevious {
            dir: backup.display().to_string(),
            version: version.clone(),
            moved: names.clone(),
            discarded: discarded.as_ref().map(|path| path.display().to_string()),
        });
        if let Some(place) = &discarded {
            fs::rename(&backup, place).map_err(|error| SetupError::io(&backup, &error))?;
            self.discarded = Some(place.clone());
        }
        fs::create_dir(&backup).map_err(|error| SetupError::io(&backup, &error))?;
        move_all(&names, &root, &backup)?;
        let what = if version.is_empty() {
            "the earlier installation".to_string()
        } else {
            format!("Danaco Nurt {version}")
        };
        self.log.push(LogLine::answer(
            format!("{what} kept in {}", backup.display()),
            Tone::Plain,
        ));
        Ok(())
    }
}

/// Everything Restore needs.
pub(crate) struct RestoreEnv<'a> {
    /// Root of the installation.
    pub(crate) root: &'a Path,
    /// Scope of the installation, for the entry in "Installed apps".
    pub(crate) scope: Scope,
    /// Receiver of the events of progress.
    pub(crate) emit: &'a dyn Fn(ProgressEvent),
}

/// Sends the event of a stage of Restore.
fn restore_event(env: &RestoreEnv<'_>, stage: &str, state: StageState, log: Vec<LogLine>) {
    let mut overall = 0.0;
    for (name, weight) in RESTORE_STAGES {
        if name == stage {
            if state != StageState::Running {
                overall += weight;
            }
            break;
        }
        overall += weight;
    }
    (env.emit)(ProgressEvent {
        stage: stage.to_string(),
        state,
        overall,
        log,
    });
}

/// Puts the previous version back: the current version goes to `<root>\backup` and the previous
/// one to the root, and the entry in "Installed apps" names the version that came back. A failure
/// leaves both versions where they were.
pub(crate) fn restore_previous(env: &RestoreEnv<'_>) -> SetupResult<Summary> {
    let root = env.root;
    let backup = root.join(PREVIOUS_DIR);
    restore_event(
        env,
        "read",
        StageState::Running,
        vec![LogLine::command("read", &backup.display().to_string())],
    );
    let Some(previous) = previous_version(root) else {
        return Err(SetupError::new(
            "no-previous-version",
            format!(
                "{} holds no version with a readable setup log",
                backup.display()
            ),
        ));
    };
    let current = version_of(root);
    restore_event(
        env,
        "read",
        StageState::Done,
        vec![LogLine::answer(
            format!("previous {previous}, current {current}"),
            Tone::Plain,
        )],
    );
    restore_event(env, "swap", StageState::Running, Vec::new());
    swap(root, &backup)?;
    restore_event(
        env,
        "swap",
        StageState::Done,
        vec![LogLine::answer(
            format!(
                "{previous} in {}, {current} in {}",
                root.display(),
                backup.display()
            ),
            Tone::Ok,
        )],
    );
    restore_event(env, "register", StageState::Running, Vec::new());
    let mut warnings = Vec::new();
    if let Err(error) = registry::set_display_version(env.scope, &previous) {
        warnings.push(format!(
            "the entry in Installed apps keeps {current}: {error}"
        ));
    }
    restore_event(
        env,
        "register",
        StageState::Done,
        vec![LogLine::answer(
            format!("Installed apps: Danaco Nurt {previous}"),
            Tone::Ok,
        )],
    );
    Ok(Summary {
        bin: root.join("bin").display().to_string(),
        root: root.display().to_string(),
        version: previous,
        scope: env.scope.name().to_string(),
        entries: setup_log::read(&root.join(setup_log::FILE_NAME))
            .map_or(0, |records| records.len() as u64),
        warnings,
        ..Summary::default()
    })
}

/// Swaps the installation in the root with the one in `backup` through a work folder; a failure
/// puts everything back.
fn swap(root: &Path, backup: &Path) -> SetupResult<()> {
    let work: PathBuf = root.join(format!("{SWAP_PREFIX}{}", std::process::id()));
    fs::create_dir(&work).map_err(|error| SetupError::io(&work, &error))?;
    let current = installed_names(root);
    move_all(&current, root, &work).inspect_err(|_| {
        let _ = fs::remove_dir(&work);
    })?;
    let previous = installed_names(backup);
    if let Err(error) = move_all(&previous, backup, root) {
        let _ = move_all(&current, &work, root);
        let _ = fs::remove_dir(&work);
        return Err(error);
    }
    fs::remove_dir(backup)
        .and_then(|()| fs::rename(&work, backup))
        .map_err(|error| SetupError::io(backup, &error))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
