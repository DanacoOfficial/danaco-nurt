// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-pester::tests::harness
// Responsibility:   Test support: running PowerShell files, reading reports and judging results.
// Dependencies:     toml
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Test support shared by the test crates of `nurt-ps-pester`.
//!
//! [`run_pwsh_file`] is the single connection point to the interpreter. The
//! harness runs a generated wrapper script with it; the wrapper imports the
//! built-in `Pester` module, runs the test files and prints one line per
//! test (`PESTER_TEST`) and one summary line (`PESTER_RESULT`), which
//! [`parse_report`] reads.

#![allow(dead_code, reason = "each test crate uses a part of the helpers")]

use std::path::{Path, PathBuf};
use std::process::Command;

/// Name of the environment variable that holds the path of the program that
/// runs PowerShell files: the `nurt` binary, or a link named `pwsh`.
pub(crate) const ENV_BINARY: &str = "NURT_PS_BIN";

/// Tests with these tags are excluded from the upstream run.
pub(crate) const EXCLUDED_TAGS: [&str; 3] = ["RequireAdminOnWindows", "RequireSudoOnUnix", "Slow"];

/// Text in a test file that excludes the file from the upstream run: the
/// features the interpreter does not provide (`Add-Type`, COM, reflection,
/// remoting, Windows PowerShell 5.1).
pub(crate) const EXCLUDED_MARKERS: [&str; 8] = [
    "Add-Type",
    "-ComObject",
    "System.Reflection",
    "Enter-PSSession",
    "New-PSSession",
    "Invoke-Command -ComputerName",
    "WindowsPowerShell",
    "powershell.exe",
];

/// Directories of the upstream tests below `test/powershell` that make up
/// layer T1; the directories named `DotNet` are left out.
pub(crate) const T1_DIRECTORIES: [&str; 9] = [
    "Language/Parser",
    "Language/Operators",
    "Language/Scripting",
    "Language/Classes",
    "Language/Interop",
    "Modules/Microsoft.PowerShell.Utility",
    "Modules/Microsoft.PowerShell.Management",
    "Modules/Microsoft.PowerShell.Core",
    "engine/Basic",
];

/// Directories counted for the gate G1.
pub(crate) const G1_DIRECTORIES: [&str; 3] = [
    "Language/Parser",
    "Language/Operators",
    "Language/Scripting",
];

/// Runs the PowerShell file `path` in the interpreter and returns the exit
/// code and the text the file wrote to standard output and standard error.
///
/// The function starts the program named by [`ENV_BINARY`], or else the
/// `nurt` executable of the same build (`cargo build -p nurt-cli` before the
/// tests), with the arguments `pwsh -NoProfile -NonInteractive -File`. When
/// neither exists, the result is exit code `-1` and a message.
#[must_use]
pub(crate) fn run_pwsh_file(path: &Path) -> (i32, String) {
    run_pwsh_file_with_env(path, &[])
}

/// The `nurt` executable of the same build as the test, in the directory of
/// the build profile above `deps`, when cargo built it.
fn built_executable() -> Option<PathBuf> {
    let test = std::env::current_exe().ok()?;
    let profile = test.parent()?.parent()?;
    let name = if cfg!(windows) { "nurt.exe" } else { "nurt" };
    let candidate = profile.join(name);
    candidate.is_file().then_some(candidate)
}

/// As [`run_pwsh_file`], with additional environment variables for the run,
/// for example `PSModulePath` to point at a directory with the module.
#[must_use]
pub(crate) fn run_pwsh_file_with_env(path: &Path, environment: &[(&str, &str)]) -> (i32, String) {
    let Some(binary) = std::env::var_os(ENV_BINARY)
        .map(PathBuf::from)
        .or_else(built_executable)
    else {
        return (
            -1,
            format!("{ENV_BINARY} is not set and no nurt executable is built next to the tests"),
        );
    };
    let stem = binary
        .file_stem()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let mut command = Command::new(&binary);
    if !matches!(stem.as_str(), "pwsh" | "powershell" | "pwsh-preview") {
        command.arg("pwsh");
    }
    command
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(path);
    for (name, value) in environment {
        command.env(name, value);
    }
    match command.output() {
        Ok(output) => {
            let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            (output.status.code().unwrap_or(-1), text)
        }
        Err(error) => (-1, format!("cannot start {}: {error}", binary.display())),
    }
}

/// One test of a report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TestOutcome {
    /// Names of the blocks and the test joined with ` > `.
    pub(crate) path: String,
    /// `Passed`, `Failed`, `Skipped` or `NotRun`.
    pub(crate) result: String,
}

/// The report of one run of `Invoke-Pester`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    /// Number of passed tests.
    pub(crate) passed: usize,
    /// Number of failed tests and failed blocks.
    pub(crate) failed: usize,
    /// Number of skipped tests.
    pub(crate) skipped: usize,
    /// Number of tests that were not run.
    pub(crate) not_run: usize,
    /// The tests in the order of the run.
    pub(crate) tests: Vec<TestOutcome>,
}

/// Reads the lines `PESTER_TEST` and `PESTER_RESULT` of an output; `None`
/// when the output has no `PESTER_RESULT` line.
#[must_use]
pub(crate) fn parse_report(output: &str) -> Option<Report> {
    let mut report = Report::default();
    let mut found = false;
    for line in output.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.as_slice() {
            ["PESTER_TEST", result, path] => report.tests.push(TestOutcome {
                path: (*path).to_owned(),
                result: (*result).to_owned(),
            }),
            ["PESTER_RESULT", passed, failed, skipped, not_run] => {
                report.passed = passed.parse().ok()?;
                report.failed = failed.parse().ok()?;
                report.skipped = skipped.parse().ok()?;
                report.not_run = not_run.parse().ok()?;
                found = true;
            }
            _ => {}
        }
    }
    found.then_some(report)
}

/// The text of the wrapper script that runs the test file `file` and prints
/// the report.
#[must_use]
pub(crate) fn wrapper_script(file: &Path, exclude_tags: &[&str]) -> String {
    let path = file.to_string_lossy().replace('\'', "''");
    let tags = exclude_tags
        .iter()
        .map(|tag| format!("'{}'", tag.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "Import-Module Pester\n\
         $run = Invoke-Pester -Path '{path}' -Output None -PassThru -ExcludeTag @({tags})\n\
         $entries = @($run.Tests) + @($run.Failed | Where-Object {{ $_.Kind -ne 'Test' }})\n\
         foreach ($entry in $entries) {{\n\
         \x20   \"PESTER_TEST`t$($entry.Result)`t$($entry.Path)\"\n\
         }}\n\
         \"PESTER_RESULT`t$($run.PassedCount)`t$($run.FailedCount)`t$($run.SkippedCount)`t$($run.NotRunCount)\"\n"
    )
}

/// One entry of `xfail.toml` or `must-pass.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Path of the test file below `test/powershell`.
    pub(crate) file: String,
    /// Names of the blocks and the test joined with ` > `, or `*`.
    pub(crate) name: String,
    /// The reason of the entry.
    pub(crate) reason: String,
}

impl Entry {
    /// Whether the entry selects the test `test_path` of the file `file`.
    #[must_use]
    pub(crate) fn matches(&self, file: &str, test_path: &str) -> bool {
        self.file == file && (self.name == "*" || self.name == test_path)
    }
}

/// Reads the array `table` (`xfail` or `must_pass`) of the TOML text.
///
/// # Errors
///
/// A message when the text is not TOML or an entry has no `file`.
pub(crate) fn parse_entries(text: &str, table: &str) -> Result<Vec<Entry>, String> {
    let root: toml::Table = text
        .parse()
        .map_err(|error| format!("invalid TOML: {error}"))?;
    let Some(value) = root.get(table) else {
        return Ok(Vec::new());
    };
    let Some(items) = value.as_array() else {
        return Err(format!("{table} is not an array"));
    };
    let mut entries = Vec::new();
    for item in items {
        let field = |name: &str| item.get(name).and_then(toml::Value::as_str);
        let Some(file) = field("file") else {
            return Err(format!("an entry of {table} has no file"));
        };
        entries.push(Entry {
            file: file.to_owned(),
            name: field("name").unwrap_or("*").to_owned(),
            reason: field("reason").unwrap_or_default().to_owned(),
        });
    }
    Ok(entries)
}

/// The run of one test file.
#[derive(Clone, Debug)]
pub(crate) struct FileRun {
    /// Path of the test file below `test/powershell`.
    pub(crate) file: String,
    /// The report; `None` when the run printed none.
    pub(crate) report: Option<Report>,
    /// The exit code of the wrapper.
    pub(crate) exit_code: i32,
    /// The output of the wrapper.
    pub(crate) output: String,
}

/// The comparison of the runs with the expectations.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Verdict {
    /// Failed tests that are not in the list of expected failures.
    pub(crate) unexpected_failures: Vec<String>,
    /// Tests of the list of expected failures that passed.
    pub(crate) unexpected_passes: Vec<String>,
    /// Required tests that failed or did not run.
    pub(crate) must_pass_failures: Vec<String>,
    /// Passed tests of the files of gate G1.
    pub(crate) g1_passed: usize,
    /// Failed tests of the files of gate G1.
    pub(crate) g1_failed: usize,
    /// Passed tests of all files.
    pub(crate) all_passed: usize,
    /// Failed tests of all files.
    pub(crate) all_failed: usize,
}

impl Verdict {
    /// Whether the gate G3 holds: no unexpected result and every required
    /// test passed.
    #[must_use]
    pub(crate) fn g3_holds(&self) -> bool {
        self.unexpected_failures.is_empty()
            && self.unexpected_passes.is_empty()
            && self.must_pass_failures.is_empty()
    }

    /// Share of passed tests of the files of gate G1, in percent; 100 when
    /// there is none.
    #[must_use]
    pub(crate) fn g1_percent(&self) -> f64 {
        percent(self.g1_passed, self.g1_failed)
    }

    /// Share of passed tests of all files, in percent; 100 when there is
    /// none.
    #[must_use]
    pub(crate) fn g2_percent(&self) -> f64 {
        percent(self.all_passed, self.all_failed)
    }
}

fn percent(passed: usize, failed: usize) -> f64 {
    let total = passed + failed;
    if total == 0 {
        return 100.0;
    }
    let count = |value: usize| f64::from(u32::try_from(value).unwrap_or(u32::MAX));
    count(passed) * 100.0 / count(total)
}

/// Compares the runs with the lists of expected failures and required tests.
#[must_use]
pub(crate) fn judge(runs: &[FileRun], xfail: &[Entry], must_pass: &[Entry]) -> Verdict {
    let mut verdict = Verdict::default();
    for run in runs {
        judge_run(run, xfail, &mut verdict);
    }
    for entry in must_pass {
        judge_required(entry, runs, &mut verdict);
    }
    verdict
}

fn judge_run(run: &FileRun, xfail: &[Entry], verdict: &mut Verdict) {
    let in_g1 = G1_DIRECTORIES
        .iter()
        .any(|directory| run.file.starts_with(&format!("{directory}/")));
    let Some(report) = &run.report else {
        if !xfail.iter().any(|entry| entry.matches(&run.file, "*")) {
            verdict.unexpected_failures.push(format!(
                "{} :: no report (exit code {})",
                run.file, run.exit_code
            ));
        }
        return;
    };
    verdict.all_passed += report.passed;
    verdict.all_failed += report.failed;
    if in_g1 {
        verdict.g1_passed += report.passed;
        verdict.g1_failed += report.failed;
    }
    let whole_file_listed = xfail
        .iter()
        .any(|entry| entry.file == run.file && entry.name == "*");
    if whole_file_listed && report.failed == 0 && report.passed > 0 {
        verdict
            .unexpected_passes
            .push(format!("{} :: every test passed", run.file));
    }
    for test in &report.tests {
        let listed = xfail
            .iter()
            .any(|entry| entry.matches(&run.file, &test.path));
        match test.result.as_str() {
            "Failed" if !listed => verdict
                .unexpected_failures
                .push(format!("{} :: {}", run.file, test.path)),
            "Passed" if listed && !whole_file_listed => verdict
                .unexpected_passes
                .push(format!("{} :: {}", run.file, test.path)),
            _ => {}
        }
    }
}

fn judge_required(entry: &Entry, runs: &[FileRun], verdict: &mut Verdict) {
    let mut found = false;
    for run in runs.iter().filter(|run| run.file == entry.file) {
        let Some(report) = &run.report else {
            continue;
        };
        for test in report
            .tests
            .iter()
            .filter(|test| entry.matches(&run.file, &test.path))
        {
            found = true;
            if test.result == "Failed" {
                verdict
                    .must_pass_failures
                    .push(format!("{} :: {}", run.file, test.path));
            }
        }
    }
    if !found {
        verdict
            .must_pass_failures
            .push(format!("{} :: {} (no test ran)", entry.file, entry.name));
    }
}

/// Whether the relative path `relative` (with `/`) of a test file belongs to
/// layer T1: it is a `.Tests.ps1` file in one of [`T1_DIRECTORIES`] and not
/// below a directory named `DotNet`.
#[must_use]
pub(crate) fn is_t1_path(relative: &str) -> bool {
    if !relative.ends_with(".Tests.ps1") {
        return false;
    }
    if relative.split('/').any(|part| part == "DotNet") {
        return false;
    }
    T1_DIRECTORIES
        .iter()
        .any(|directory| relative.starts_with(&format!("{directory}/")))
}

/// Whether the text of a test file uses a feature that is excluded from the
/// upstream run.
#[must_use]
pub(crate) fn has_excluded_marker(text: &str) -> bool {
    EXCLUDED_MARKERS.iter().any(|marker| text.contains(marker))
}

/// The files of layer T1 below `root` (the directory `test/powershell`) as
/// relative paths with `/`, in sorted order, without the files that use an
/// excluded feature.
#[must_use]
pub(crate) fn collect_t1_files(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    collect_into(root, root, &mut found);
    found.sort();
    found
}

fn collect_into(root: &Path, directory: &Path, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_into(root, &path, found);
            continue;
        }
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let relative = relative.to_string_lossy().replace('\\', "/");
        if !is_t1_path(&relative) {
            continue;
        }
        let excluded = std::fs::read_to_string(&path).is_ok_and(|text| has_excluded_marker(&text));
        if !excluded {
            found.push(relative);
        }
    }
}

/// Downloads the tests of the tag `tag` of `PowerShell/PowerShell` into
/// `destination` with Git and returns the directory `test/powershell`.
///
/// # Errors
///
/// A message when Git cannot be started or one of its commands fails.
pub(crate) fn fetch_upstream(destination: &Path, tag: &str) -> Result<PathBuf, String> {
    let target = destination.to_string_lossy().into_owned();
    run_git(
        &[
            "clone",
            "--depth",
            "1",
            "--filter=blob:none",
            "--sparse",
            "--branch",
            tag,
            "https://github.com/PowerShell/PowerShell",
            target.as_str(),
        ],
        None,
    )?;
    run_git(
        &["sparse-checkout", "set", "test/powershell"],
        Some(destination),
    )?;
    Ok(destination.join("test").join("powershell"))
}

fn run_git(arguments: &[&str], directory: Option<&Path>) -> Result<(), String> {
    let mut command = Command::new("git");
    command.args(arguments);
    if let Some(directory) = directory {
        command.current_dir(directory);
    }
    let output = command
        .output()
        .map_err(|error| format!("cannot start git: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git {} failed: {}",
            arguments.first().copied().unwrap_or_default(),
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
