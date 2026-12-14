// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::tests::corpus
// Responsibility:   Harness of the corpus of batch files and of the table of batch file arguments (T4).
// Dependencies:     serde, serde_json, tempfile, toml
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Runs the cases of `tests/cmd/corpus` as `tests/cmd/README.md` section 2.3
//! defines them and compares the result with the golden files, and runs the
//! cases of `tests/cmd/bat-args.toml` (section 6).
//!
//! A case with `platform = "windows"` runs only on Windows. A case without a
//! golden file is skipped. Every failure is collected, and the test fails
//! once with the list.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests report a failure by unwrapping"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use nurt_cmd::env::Environment;
use nurt_cmd::interp::Io;
use serde::Deserialize;

/// The cases change the current directory of the process, so they run one
/// at a time.
static DIRECTORY: Mutex<()> = Mutex::new(());

/// The directory `tests/cmd` of the repository.
fn tests_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/cmd")
}

/// The settings of `<case>.run.json`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RunSettings {
    args_raw: String,
    stdin: String,
    command_line: Option<String>,
    env_report: Vec<String>,
    platform: Option<String>,
}

/// The golden file of a case.
#[derive(Debug, Deserialize)]
struct Golden {
    exit_code: i32,
    stdout: String,
    stderr: String,
    cwd: Option<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

/// What a run produced.
struct Outcome {
    exit_code: i32,
    stdout: String,
    stderr: String,
}

/// Runs `command_line` as `cmd.exe` would in `directory`.
fn run_in(directory: &Path, command_line: &str, stdin: &str) -> Outcome {
    let _guard = DIRECTORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let previous = std::env::current_dir().unwrap();
    std::env::set_current_dir(directory).unwrap();
    let captured = Io::captured(stdin);
    let exit_code =
        nurt_cmd::run_command_line(command_line, Environment::from_process(), captured.io);
    std::env::set_current_dir(previous).unwrap();
    Outcome {
        exit_code,
        stdout: captured.stdout.text(),
        stderr: captured.stderr.text(),
    }
}

/// Copies the files of a directory tree.
fn copy_tree(source: &Path, target: &Path) {
    std::fs::create_dir_all(target).unwrap();
    for entry in std::fs::read_dir(source).unwrap().flatten() {
        let path = entry.path();
        let destination = target.join(entry.file_name());
        if path.is_dir() {
            copy_tree(&path, &destination);
        } else {
            std::fs::copy(&path, &destination).unwrap();
        }
    }
}

/// Runs one case and returns the differences from its golden file.
fn check_case(directory: &Path, name: &str) -> Vec<String> {
    let golden_path = directory.join(format!("{name}.golden"));
    let Ok(golden_text) = std::fs::read_to_string(&golden_path) else {
        return Vec::new();
    };
    let settings: RunSettings = std::fs::read_to_string(directory.join(format!("{name}.run.json")))
        .map(|text| serde_json::from_str(&text).unwrap())
        .unwrap_or_default();
    if settings.platform.as_deref() == Some("windows") && !cfg!(windows) {
        return Vec::new();
    }
    let golden: Golden = toml::from_str(&golden_text).unwrap();
    let work = tempfile::tempdir().unwrap();
    let case_dir = work.path().join("case");
    let meta_dir = work.path().join("meta");
    std::fs::create_dir_all(&case_dir).unwrap();
    std::fs::create_dir_all(&meta_dir).unwrap();
    // The directory of the case as the started processes report it: on macOS
    // the temporary directory `/var/folders` is a link to `/private/var/folders`.
    let case_dir = if cfg!(windows) {
        case_dir
    } else {
        case_dir.canonicalize().unwrap()
    };
    let files = directory.join(format!("{name}.files"));
    if files.is_dir() {
        copy_tree(&files, &case_dir);
    }
    let script = case_dir.join(format!("{name}.cmd"));
    std::fs::copy(directory.join(format!("{name}.cmd")), &script).unwrap();
    let script_text = script.display().to_string();
    let command_line = match &settings.command_line {
        Some(line) => line.replace("{SCRIPT}", &script_text),
        None => {
            let wrapper = meta_dir.join("wrap.cmd");
            let meta = meta_dir.display().to_string();
            let separator = std::path::MAIN_SEPARATOR;
            let text = format!(
                "@call \"{script_text}\" {}\r\n@set \"NURT_CASE_RC=%ERRORLEVEL%\"\r\n@>\"{meta}{separator}cwd.txt\" cd\r\n@>\"{meta}{separator}env.txt\" set\r\n@exit %NURT_CASE_RC%\r\n",
                settings.args_raw
            );
            std::fs::write(&wrapper, text).unwrap();
            format!("/d /c \"{}\"", wrapper.display())
        }
    };
    let outcome = run_in(&case_dir, &command_line, &settings.stdin);
    let case_text = case_dir.display().to_string();
    let expected = |text: &str| text.replace("{CASE_DIR}", &case_text);
    let mut differences = Vec::new();
    if outcome.exit_code != golden.exit_code {
        differences.push(format!(
            "exit code {} instead of {}",
            outcome.exit_code, golden.exit_code
        ));
    }
    if outcome.stdout != expected(&golden.stdout) {
        differences.push(format!(
            "stdout {:?} instead of {:?}",
            outcome.stdout,
            expected(&golden.stdout)
        ));
    }
    if outcome.stderr != expected(&golden.stderr) {
        differences.push(format!(
            "stderr {:?} instead of {:?}",
            outcome.stderr,
            expected(&golden.stderr)
        ));
    }
    if let Some(cwd) = &golden.cwd
        && let Ok(actual) = std::fs::read_to_string(meta_dir.join("cwd.txt"))
        && actual.trim_end() != expected(cwd)
    {
        differences.push(format!(
            "cwd {:?} instead of {:?}",
            actual.trim_end(),
            expected(cwd)
        ));
    }
    if !golden.env.is_empty()
        && let Ok(listing) = std::fs::read_to_string(meta_dir.join("env.txt"))
    {
        for (variable, value) in &golden.env {
            let actual = listing.lines().find_map(|line| {
                let (key, rest) = line.split_once('=')?;
                key.eq_ignore_ascii_case(variable).then(|| rest.to_owned())
            });
            if actual.as_deref() != Some(expected(value).as_str()) {
                differences.push(format!(
                    "variable {variable} is {actual:?} instead of {value:?}"
                ));
            }
        }
    }
    let _ = settings.env_report;
    differences
        .into_iter()
        .map(|difference| format!("{name}: {difference}"))
        .collect()
}

#[test]
fn the_cases_of_the_corpus_give_their_golden_results() {
    let corpus = tests_root().join("corpus");
    let mut failures = Vec::new();
    let mut checked = 0;
    for area in std::fs::read_dir(&corpus).unwrap().flatten() {
        if !area.path().is_dir() {
            continue;
        }
        let mut names: Vec<String> = std::fs::read_dir(area.path())
            .unwrap()
            .flatten()
            .filter_map(|entry| {
                let file = entry.file_name().to_string_lossy().into_owned();
                file.strip_suffix(".cmd").map(str::to_owned)
            })
            .collect();
        names.sort();
        for name in names {
            checked += 1;
            failures.extend(check_case(&area.path(), &name));
        }
    }
    assert!(checked > 0, "no case found in {}", corpus.display());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// One case of `bat-args.toml`.
#[derive(Debug, Deserialize)]
struct BatArgsCase {
    id: String,
    command_line: String,
    expected_args: Vec<String>,
    expected_star: String,
}

/// The table `bat-args.toml`.
#[derive(Debug, Deserialize)]
struct BatArgsTable {
    #[serde(rename = "case")]
    cases: Vec<BatArgsCase>,
}

#[test]
fn batch_files_receive_the_arguments_of_their_callers() {
    let text = std::fs::read_to_string(tests_root().join("bat-args.toml")).unwrap();
    let table: BatArgsTable = toml::from_str(&text).unwrap();
    let mut failures = Vec::new();
    for case in &table.cases {
        let work = tempfile::tempdir().unwrap();
        let count = case.expected_args.len() + 1;
        let mut script = String::from("@echo off\r\n");
        for index in 1..=count.min(9) {
            script.push_str(&format!("echo(%{index}\r\n"));
        }
        script.push_str("echo(%*\r\n");
        std::fs::write(work.path().join("t.bat"), script).unwrap();
        let line = case
            .command_line
            .strip_prefix("cmd.exe")
            .unwrap_or(&case.command_line);
        let outcome = run_in(work.path(), line, "");
        let mut expected: Vec<String> = case.expected_args.clone();
        if count <= 9 {
            expected.push(String::new());
        }
        expected.push(case.expected_star.clone());
        let actual: Vec<String> = outcome.stdout.lines().map(str::to_owned).collect();
        if actual != expected {
            failures.push(format!("{}: {actual:?} instead of {expected:?}", case.id));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
