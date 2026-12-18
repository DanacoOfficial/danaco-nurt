// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_test.rs
// Responsibility:   Tests of the engine on Windows: install, undo, repair and the rollback of failed runs with injected faults.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the engine.
//!
//! The tests never change the registry of the account: in a test build both scopes of the
//! registry module are keys of a private tree below `HKCU\Software\DanacoNurtInstallerTests`,
//! which each test removes when its fixture is dropped. The tests still run one at a time, because
//! they share that tree. Every test works in its own folder below the temporary directory.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a failed step of a test has to stop the test with a message"
)]
#![allow(
    clippy::cognitive_complexity,
    reason = "a scenario test lists the state of the machine before and after one run"
)]

use std::cell::{Cell, RefCell};
use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::*;
use crate::model::ConfigChoices;
use crate::path_variable;
use crate::registry::{self, Snapshot, UNINSTALL_KEY};

static SERIAL: Mutex<()> = Mutex::new(());
static COUNTER: AtomicU32 = AtomicU32::new(0);

const VERSION: &str = "0.1.2";
const POWERSHELL_DEFAULT: &str = "{61c54bbd-c2c6-5271-96e7-009a87ff44bf}";

/// Lets the tests run one at a time, because they share the test registry.
fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A folder of one test with the directories of a user inside it.
struct Fixture {
    /// Folder of the test.
    base: PathBuf,
    /// Directories of the user of the test.
    user: UserPaths,
    /// Folders whose writes the test denied.
    denied: RefCell<Vec<PathBuf>>,
}

impl Fixture {
    /// A new empty folder of a test with a clean test registry.
    fn new() -> Self {
        let number = COUNTER.fetch_add(1, Ordering::SeqCst);
        let base =
            std::env::temp_dir().join(format!("nurt-setup-test-{}-{number}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        registry::discard_test_hive();
        let user = UserPaths {
            profile: base.join("user"),
            appdata: base.join("user\\AppData\\Roaming"),
            local_appdata: base.join("user\\AppData\\Local"),
            documents: base.join("user\\Documents"),
            desktop: base.join("user\\Desktop"),
        };
        fs::create_dir_all(&user.desktop).unwrap();
        Self {
            base,
            user,
            denied: RefCell::new(Vec::new()),
        }
    }

    /// The folder of `nurt.exe` in the test.
    fn bin(&self) -> PathBuf {
        self.base.join("Programs\\Nurt\\bin")
    }

    /// The root of the installation in the test.
    fn root(&self) -> PathBuf {
        self.base.join("Programs\\Nurt")
    }

    /// Options with every optional part that works in a folder of the test.
    fn full(&self) -> Options {
        Options {
            scope: Scope::User,
            dir: self.bin().display().to_string(),
            path: true,
            docs: true,
            start_menu: true,
            terminal_profile: true,
            terminal_default: true,
            desktop: true,
            quick_launch: true,
            completions: true,
            write_config: true,
            config: ConfigChoices::default(),
            interpreters: false,
            replace_cmd: false,
        }
    }

    /// Options with the parts that need no shell: files, registry and `PATH`.
    fn basic(&self) -> Options {
        Options {
            start_menu: false,
            terminal_profile: false,
            terminal_default: false,
            desktop: false,
            quick_launch: false,
            completions: false,
            write_config: false,
            ..self.full()
        }
    }

    /// Path of `settings.json` of Windows Terminal of the user of the test.
    fn terminal_settings(&self) -> PathBuf {
        self.user
            .local_appdata
            .join("Packages\\Microsoft.WindowsTerminal_8wekyb3d8bbwe\\LocalState\\settings.json")
    }

    /// Writes settings of Windows Terminal with Windows PowerShell as the default profile and
    /// returns their text.
    fn write_terminal_settings(&self) -> String {
        let path = self.terminal_settings();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = format!(
            "{{\n  \"defaultProfile\": \"{POWERSHELL_DEFAULT}\",\n  \"profiles\": {{ \"list\": [] }}\n}}\n"
        );
        fs::write(&path, &text).unwrap();
        text
    }

    /// Denies the creation of files and folders in a directory for everyone.
    fn deny_writes(&self, directory: &Path) {
        let status = Command::new("icacls")
            .arg(directory)
            .args(["/deny", "*S-1-1-0:(OI)(CI)(WD,AD)"])
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "icacls: {}",
            String::from_utf8_lossy(&status.stdout)
        );
        self.denied.borrow_mut().push(directory.to_path_buf());
    }

    /// Removes the denials that `deny_writes` added.
    fn allow_writes(&self) {
        for directory in self.denied.borrow_mut().drain(..) {
            let _ = Command::new("icacls")
                .arg(&directory)
                .args(["/remove:d", "*S-1-1-0"])
                .output();
        }
    }
}

impl Drop for Fixture {
    /// Removes the denials, the folder of the test and the test registry.
    fn drop(&mut self) {
        self.allow_writes();
        let _ = fs::remove_dir_all(&self.base);
        registry::discard_test_hive();
    }
}

/// The files below a folder, relative and sorted; empty when the folder does not exist.
fn tree(root: &Path) -> Vec<String> {
    /// Adds the entries below `directory` to `out`, relative to `base`.
    fn walk(base: &Path, directory: &Path, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let relative = path.strip_prefix(base).unwrap().display().to_string();
            if path.is_dir() {
                out.push(format!("{relative}\\"));
                walk(base, &path, out);
            } else {
                out.push(relative);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

/// Result of an installation run in a test, with the events it sent.
struct Outcome {
    /// Summary or failure of the run.
    result: Result<Summary, Failure>,
    /// Events of progress in their order.
    events: Vec<ProgressEvent>,
}

/// Runs an installation that cancels when `cancel` accepts an event.
fn install_with(
    options: &Options,
    user: &UserPaths,
    cancel: &dyn Fn(&ProgressEvent) -> bool,
) -> Outcome {
    install_with_policy(options, user, cancel, &|_| true)
}

/// Runs an installation that cancels when `cancel` accepts an event, with `profile_runs` as the
/// execution policy of PowerShell.
fn install_with_policy(
    options: &Options,
    user: &UserPaths,
    cancel: &dyn Fn(&ProgressEvent) -> bool,
    profile_runs: &dyn Fn(&Path) -> bool,
) -> Outcome {
    let events: RefCell<Vec<ProgressEvent>> = RefCell::new(Vec::new());
    let stop = Cell::new(false);
    let emit = |event: ProgressEvent| {
        if cancel(&event) {
            stop.set(true);
        }
        events.borrow_mut().push(event);
    };
    let cancelled = || stop.get();
    let env = Env {
        options,
        user,
        version: VERSION,
        emit: &emit,
        cancel: &cancelled,
        pace: false,
        profile_runs,
    };
    let result = install(&env);
    Outcome {
        result,
        events: events.into_inner(),
    }
}

/// Runs an installation without cancel.
fn install_plain(options: &Options, user: &UserPaths) -> Outcome {
    install_with(options, user, &|_| false)
}

/// Undoes the installation in `root`.
fn undo_run(root: &Path, user: &UserPaths, remove_config: bool) -> Result<Summary, SetupError> {
    let emit = |_: ProgressEvent| {};
    undo(&UndoEnv {
        root,
        user,
        remove_config,
        emit: &emit,
        pace: false,
    })
}

/// State of the uninstall key of the user.
fn registry_state() -> Snapshot {
    registry::capture(Scope::User, UNINSTALL_KEY).unwrap()
}

/// State of the App Paths key of the user.
fn app_paths_state() -> Snapshot {
    registry::capture(Scope::User, registry::APP_PATHS_KEY).unwrap()
}

/// `PATH` of the user.
fn user_path() -> Option<String> {
    path_variable::read_path(Scope::User).unwrap()
}

/// Opens a file without sharing, so that nothing else can change or remove it.
fn lock(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap()
}

/// The failure of a run that has to fail.
fn failure(outcome: Outcome) -> Failure {
    match outcome.result {
        Ok(_) => panic!("the run was expected to fail"),
        Err(failure) => failure,
    }
}

/// The summary of a run that has to succeed.
fn success(outcome: Outcome) -> Summary {
    match outcome.result {
        Ok(summary) => summary,
        Err(failure) => panic!("the run failed in {}: {}", failure.stage, failure.error),
    }
}

#[path = "engine_install_test.rs"]
mod engine_install_test;
#[path = "engine_interpreters_test.rs"]
mod engine_interpreters_test;
#[path = "engine_plan_test.rs"]
mod engine_plan_test;
#[path = "engine_previous_version_test.rs"]
mod engine_previous_version_test;
#[path = "engine_repair_test.rs"]
mod engine_repair_test;
#[path = "engine_rollback_test.rs"]
mod engine_rollback_test;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
