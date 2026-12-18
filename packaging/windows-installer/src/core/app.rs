// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/app.rs
// Responsibility:   Process level of the setup: startup facts, elevation, relaunch and deletion after the exit.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Process level of the setup.
//!
//! The wizard runs as the user. The runs of the scope for all users go to a copy of this
//! program that the system starts elevated (`--worker <job>`; module `runner`). The
//! window and the splash never run elevated.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cli::{self, Cli};
use crate::engine;
use crate::error::{SetupError, SetupResult};
use crate::model::{Existing, Options, UserPaths};
pub(crate) use crate::runner::{
    Runner, log_finish, start_install, start_restore, start_undo, worker,
};
use crate::shortcuts::CREATE_NO_WINDOW;
use crate::{paths, payload, registry, sys};

/// Version of the program that this setup installs.
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Rust target of this setup.
pub(crate) const TARGET: &str = if cfg!(target_arch = "aarch64") {
    "aarch64-pc-windows-msvc"
} else {
    "x86_64-pc-windows-msvc"
};

/// Flag of `CreateProcess`: detached from the console of the parent.
const DETACHED_PROCESS: u32 = 0x0000_0008;

/// Facts that the process establishes before any screen opens.
#[derive(Debug, Clone)]
pub(crate) struct Startup {
    /// The command line.
    pub(crate) cli: Cli,
    /// Directories of the user.
    pub(crate) user: UserPaths,
    /// The process has administrator rights.
    pub(crate) elevated: bool,
    /// An installation of the setup that is on this machine.
    pub(crate) existing: Option<Existing>,
    /// State of a wizard that elevated itself: the choices made so far.
    pub(crate) resume: Option<Options>,
    /// Animations are enabled in Windows.
    pub(crate) animations: bool,
}

/// Prepares the startup facts from the command line.
pub(crate) fn startup(cli: Cli) -> Startup {
    let resume = cli.resume.as_ref().and_then(|path| {
        let text = fs::read_to_string(path).ok();
        let _ = fs::remove_file(path);
        text.and_then(|text| serde_json::from_str::<Options>(&text).ok())
    });
    Startup {
        user: UserPaths::current(),
        elevated: sys::is_elevated(),
        existing: find_existing(),
        resume,
        animations: sys::animations_enabled(),
        cli,
    }
}

/// The installation that the setup made, found through "Installed apps" and its setup log.
pub(crate) fn find_existing() -> Option<Existing> {
    let (scope, root, version) = registry::find_installation()?;
    let (entries, complete) = engine::inspect(&root);
    let previous = engine::previous_version(&root).unwrap_or_default();
    Some(Existing {
        version,
        root,
        scope,
        entries,
        setup_log_ok: entries > 0 && complete,
        previous,
    })
}

/// Arguments of this process after the program name.
pub(crate) fn own_arguments() -> Vec<String> {
    std::env::args().skip(1).collect()
}

/// Joins arguments into a command line.
pub(crate) fn command_line(arguments: &[String]) -> String {
    arguments
        .iter()
        .map(|argument| cli::quote(argument))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Starts this program again with the elevation prompt; `wait` returns its exit code.
pub(crate) fn relaunch_elevated(arguments: &[String], wait: bool) -> SetupResult<Option<u32>> {
    let exe = std::env::current_exe()
        .map_err(|error| SetupError::new("elevation-failed", error.to_string()))?;
    let mut full = arguments.to_vec();
    if !full.iter().any(|argument| argument == "--elevated") {
        full.push("--elevated".to_string());
    }
    sys::run_elevated(&exe, &command_line(&full), wait).map_err(|code| {
        if code == 1223 {
            SetupError::new("elevation-declined", "")
        } else {
            SetupError::new("elevation-failed", format!("error {code}"))
        }
    })
}

/// This program runs from the root of an installation, so it cannot replace or delete itself.
pub(crate) fn runs_from_installation(existing: &Existing) -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .is_some_and(|parent| {
            parent
                .to_string_lossy()
                .eq_ignore_ascii_case(&existing.root.to_string_lossy())
        })
}

/// Starts a copy of this program in the temporary directory, so that the original can be changed.
/// The copy works in the temporary directory: a shortcut opens the original in the root of the
/// installation, and a process whose working directory is that root keeps Windows from deleting it.
pub(crate) fn relaunch_from_temp(arguments: &[String], wait: bool) -> SetupResult<Option<i32>> {
    let directory = paths::temp().join(format!("nurt-setup-copy-{}", std::process::id()));
    fs::create_dir_all(&directory).map_err(|error| SetupError::io(&directory, &error))?;
    let copy = directory.join("uninstall.exe");
    payload::copy_self(&copy).map_err(|error| SetupError::io(&copy, &error))?;
    let mut full = arguments.to_vec();
    full.push("--from-temp".to_string());
    full.push(directory.display().to_string());
    let mut child = Command::new(&copy)
        .args(&full)
        .current_dir(paths::temp())
        .spawn()
        .map_err(|error| SetupError::io(&copy, &error))?;
    if wait {
        let status = child
            .wait()
            .map_err(|error| SetupError::io(&copy, &error))?;
        return Ok(status.code());
    }
    Ok(None)
}

/// Runs a command line of `cmd.exe` in the background after a pause. The line is passed as it is: the
/// quoting of the arguments of Rust would put a backslash before every quote and `cmd.exe` would not
/// read the paths that follow. `cmd.exe` works in the temporary directory, outside the directories
/// that it deletes.
fn run_after_pause(seconds: u32, commands: &str) {
    let line = format!("/D /C \"ping -n {seconds} 127.0.0.1 >nul & {commands}\"");
    let _ = Command::new("cmd.exe")
        .raw_arg(line)
        .current_dir(paths::temp())
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn();
}

/// Deletes directories after this process has ended.
pub(crate) fn delete_after_exit(directories: &[PathBuf]) {
    let commands: Vec<String> = directories
        .iter()
        .map(|directory| format!("rmdir /S /Q \"{}\"", directory.display()))
        .collect();
    run_after_pause(3, &commands.join(" & "));
}

/// Deletes a file and then its folder (when it is empty) after the program that holds the file has ended.
pub(crate) fn delete_file_after_exit(file: &Path) {
    let mut commands = format!("del /F /Q \"{}\"", file.display());
    if let Some(folder) = file.parent() {
        commands.push_str(&format!(" & rmdir \"{}\"", folder.display()));
    }
    run_after_pause(5, &commands);
}

/// Starts a program with the rights of the user, also when this process is elevated: the shell does it.
pub(crate) fn launch_with_shell(target: &Path) {
    let _ = Command::new("explorer.exe").arg(target).spawn();
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
