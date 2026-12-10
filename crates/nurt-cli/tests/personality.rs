// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/personality.rs
// Responsibility:   Tests of the selection of the compatibility interpreter by the `nurt` executable.
// Dependencies:     nurt_interp_host
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the selection of the compatibility interpreter by the `nurt`
//! executable: by the name it is started under, by `NURT_PERSONALITY` and by
//! the first argument. The exit code of an interpreter is the exit code of the
//! process.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "assertions of a test file"
)]

use std::path::Path;
use std::process::{Command, Output, Stdio};

/// Path of the binary under test. A nextest archive runs outside the build
/// directory, so the path nextest sets at run time takes precedence over the
/// compile-time path, which exists only in the build directory.
fn bin() -> &'static str {
    static PATH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        std::env::var("NEXTEST_BIN_EXE_nurt")
            .unwrap_or_else(|_| env!("CARGO_BIN_EXE_nurt").to_owned())
    })
}

/// Runs `program` with the arguments, a clean environment, the extra variables
/// and a temporary home.
fn run(program: &Path, args: &[&str], variables: &[(&str, &str)]) -> Output {
    let home = tempfile::tempdir().unwrap();
    let mut command = Command::new(program);
    command
        .args(args)
        .env_clear()
        .env("HOME", home.path())
        .env("XDG_STATE_HOME", home.path().join("state"))
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in variables {
        command.env(name, value);
    }
    // A copy of the executable written by another test thread can still be
    // open for writing in a child of that thread; starting it fails with
    // `ETXTBSY` until that child ends.
    for _ in 0..50 {
        match command.output() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            other => return other.unwrap(),
        }
    }
    command.output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Copies the executable under another file name in a new directory.
fn copy_as(name: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join(name);
    std::fs::copy(bin(), &target).unwrap();
    (dir, target)
}

#[test]
fn unknown_override_leaves_the_language_of_nurt() {
    let output = run(
        Path::new(bin()),
        &["version"],
        &[("NURT_PERSONALITY", "zsh")],
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).starts_with("nurt "));
}

#[test]
fn empty_override_leaves_the_language_of_nurt() {
    let output = run(Path::new(bin()), &["version"], &[("NURT_PERSONALITY", "")]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).starts_with("nurt "));
}

#[test]
fn override_nurt_leaves_the_language_of_nurt() {
    let output = run(
        Path::new(bin()),
        &["version"],
        &[("NURT_PERSONALITY", "nurt")],
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
}

#[test]
fn name_that_is_not_an_interpreter_stays_the_language_of_nurt() {
    let (_dir, copy) = copy_as(if cfg!(windows) { "tool.exe" } else { "tool" });
    let output = run(&copy, &["version"], &[]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).starts_with("nurt "));
}

#[test]
fn first_argument_that_is_not_an_interpreter_stays_the_language_of_nurt() {
    for argument in ["BASH", "powershell", "dash", "nurt"] {
        let output = run(Path::new(bin()), &[argument], &[]);
        let errors = text(&output.stderr);
        assert!(
            !errors.contains("is not available in this build"),
            "{argument}: {errors}"
        );
    }
}

#[cfg(not(feature = "sh"))]
#[test]
fn sh_without_its_feature_is_unavailable() {
    for name in ["sh", "bash"] {
        let output = run(Path::new(bin()), &[name, "-c", "exit 0"], &[]);
        assert_eq!(output.status.code(), Some(3), "{name}");
        assert!(text(&output.stderr).contains(&format!("nurt: {name} is not available")));
    }
}

#[cfg(not(feature = "cmd"))]
#[test]
fn cmd_without_its_feature_is_unavailable() {
    let output = run(Path::new(bin()), &["cmd", "/c", "exit 0"], &[]);
    assert_eq!(output.status.code(), Some(3));
    assert!(text(&output.stderr).contains("nurt: cmd is not available"));
}

#[cfg(not(feature = "pwsh"))]
#[test]
fn pwsh_without_its_feature_is_unavailable() {
    let output = run(Path::new(bin()), &["pwsh", "-Command", "exit 0"], &[]);
    assert_eq!(output.status.code(), Some(3));
    assert!(text(&output.stderr).contains("nurt: pwsh is not available"));
}

#[cfg(not(feature = "node"))]
#[test]
fn node_without_its_feature_is_unavailable() {
    for name in ["node", "npm", "npx"] {
        let output = run(Path::new(bin()), &[name, "--version"], &[]);
        assert_eq!(output.status.code(), Some(3), "{name}");
        assert!(text(&output.stderr).contains(&format!("nurt: {name} is not available")));
    }
}

#[cfg(all(feature = "sh", windows))]
#[test]
fn sh_on_windows_names_the_system_it_needs() {
    let output = run(Path::new(bin()), &["sh", "-c", "exit 7"], &[]);
    assert_eq!(output.status.code(), Some(1));
    let errors = text(&output.stderr);
    assert!(
        errors.contains("the shell interpreter needs a Unix system"),
        "{errors}"
    );
}

#[cfg(all(feature = "sh", unix))]
mod sh {
    use super::*;

    #[test]
    fn subcommand_ends_with_the_exit_code_of_the_script() {
        for name in ["sh", "bash"] {
            let output = run(Path::new(bin()), &[name, "-c", "exit 7"], &[]);
            assert_eq!(output.status.code(), Some(7), "{name}");
        }
    }

    #[test]
    fn override_selects_the_interpreter_for_the_nurt_executable() {
        let output = run(
            Path::new(bin()),
            &["-c", "exit 5"],
            &[("NURT_PERSONALITY", "sh")],
        );
        assert_eq!(output.status.code(), Some(5), "{}", text(&output.stderr));
    }

    #[test]
    fn override_wins_over_the_name_of_the_executable() {
        let (_dir, copy) = copy_as(if cfg!(windows) { "cmd.exe" } else { "bash" });
        let output = run(&copy, &["-c", "exit 6"], &[("NURT_PERSONALITY", "sh")]);
        assert_eq!(output.status.code(), Some(6), "{}", text(&output.stderr));
    }

    #[cfg(unix)]
    #[test]
    fn name_of_the_executable_selects_the_interpreter() {
        for name in ["sh", "bash", "dash"] {
            let (_dir, copy) = copy_as(name);
            let output = run(&copy, &["-c", "exit 9"], &[]);
            assert_eq!(output.status.code(), Some(9), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn name_with_a_directory_and_an_upper_case_extension_is_recognised() {
        let (_dir, copy) = copy_as("SH.EXE");
        let output = run(&copy, &["-c", "exit 4"], &[]);
        assert_eq!(output.status.code(), Some(4));
    }

    #[test]
    fn programs_started_by_the_interpreter_do_not_inherit_the_override() {
        let output = run(
            Path::new(bin()),
            &["-c", "echo \"[$NURT_PERSONALITY]\""],
            &[("NURT_PERSONALITY", "sh")],
        );
        assert_eq!(text(&output.stdout).trim_end(), "[]");
    }
}

#[cfg(all(feature = "cmd", windows))]
mod cmd {
    use super::*;

    #[test]
    fn subcommand_ends_with_the_exit_code_of_the_batch_line() {
        let output = run(Path::new(bin()), &["cmd", "/c", "exit 3"], &[]);
        assert_eq!(output.status.code(), Some(3));
    }

    #[test]
    fn name_of_the_executable_selects_the_interpreter() {
        let (_dir, copy) = copy_as("cmd.exe");
        let output = run(&copy, &["/c", "exit 8"], &[]);
        assert_eq!(output.status.code(), Some(8));
    }
}

#[cfg(feature = "pwsh")]
mod pwsh {
    use super::*;

    #[test]
    fn subcommand_ends_with_the_exit_code_of_the_command() {
        let output = run(Path::new(bin()), &["pwsh", "-Command", "exit 6"], &[]);
        assert_eq!(output.status.code(), Some(6), "{}", text(&output.stderr));
    }

    #[test]
    fn powershell_name_selects_the_same_interpreter() {
        let (_dir, copy) = copy_as(if cfg!(windows) {
            "powershell.exe"
        } else {
            "powershell"
        });
        let output = run(&copy, &["-Command", "exit 2"], &[]);
        assert_eq!(output.status.code(), Some(2), "{}", text(&output.stderr));
    }
}

#[cfg(feature = "node")]
mod node {
    use super::*;

    #[test]
    fn subcommand_ends_with_the_exit_code_of_the_script() {
        let output = run(
            Path::new(bin()),
            &["node", "-e", "process.exitCode = 4"],
            &[],
        );
        assert_eq!(output.status.code(), Some(4), "{}", text(&output.stderr));
    }

    #[test]
    fn nodejs_name_selects_the_same_interpreter() {
        let (_dir, copy) = copy_as(if cfg!(windows) {
            "nodejs.exe"
        } else {
            "nodejs"
        });
        let output = run(&copy, &["-e", "process.exit(3)"], &[]);
        assert_eq!(output.status.code(), Some(3), "{}", text(&output.stderr));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
