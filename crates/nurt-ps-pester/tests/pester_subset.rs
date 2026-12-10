// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-pester::tests::pester_subset
// Responsibility:   Runs the tests of the built-in Pester subset and compares the counts with the expectations.
// Dependencies:     tempfile
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the built-in Pester subset.
//!
//! Every file `tests/pester/*.Tests.ps1` names its expected result in a line
//! `# expect: passed=N failed=M skipped=K`. The ignored test installs the
//! module of the crate in a temporary directory, runs each file through
//! `Invoke-Pester` and compares the counts. The other tests check the
//! expectation lines without the interpreter.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
#![allow(
    unused_imports,
    dead_code,
    missing_docs,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

mod harness;

use std::path::{Path, PathBuf};

use harness::{ENV_BINARY, parse_report, run_pwsh_file_with_env, wrapper_script};
use nurt_ps_pester::module_files;

/// Smallest number of test files of the subset.
const MINIMUM_FILES: usize = 30;

/// Counts a test file expects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Expectation {
    passed: usize,
    failed: usize,
    skipped: usize,
}

fn pester_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("pester")
}

fn test_files() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(pester_directory())
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with(".Tests.ps1"))
        })
        .collect();
    files.sort();
    files
}

fn parse_expectation(text: &str) -> Option<Expectation> {
    let line = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("# expect:"))?;
    let mut passed = None;
    let mut failed = None;
    let mut skipped = None;
    for field in line.split_whitespace() {
        let (name, value) = field.split_once('=')?;
        let value: usize = value.parse().ok()?;
        match name {
            "passed" => passed = Some(value),
            "failed" => failed = Some(value),
            "skipped" => skipped = Some(value),
            _ => return None,
        }
    }
    Some(Expectation {
        passed: passed?,
        failed: failed?,
        skipped: skipped?,
    })
}

fn expectation_of(path: &Path) -> Expectation {
    let text = std::fs::read_to_string(path).unwrap();
    parse_expectation(&text)
        .unwrap_or_else(|| panic!("{} has no valid expect line", path.display()))
}

#[test]
fn expectation_line_is_parsed() {
    let text = "# header\n# expect: passed=3 failed=1 skipped=2\nDescribe 'x' { }\n";
    assert_eq!(
        parse_expectation(text),
        Some(Expectation {
            passed: 3,
            failed: 1,
            skipped: 2
        })
    );
}

#[test]
fn incomplete_or_unknown_expectation_lines_are_rejected() {
    assert_eq!(parse_expectation("# expect: passed=3 failed=1\n"), None);
    assert_eq!(
        parse_expectation("# expect: passed=x failed=1 skipped=0\n"),
        None
    );
    assert_eq!(
        parse_expectation("# expect: passed=1 failed=0 skipped=0 other=1\n"),
        None
    );
    assert_eq!(parse_expectation("no expectation\n"), None);
}

#[test]
fn the_subset_has_enough_test_files() {
    assert!(
        test_files().len() >= MINIMUM_FILES,
        "{}",
        test_files().len()
    );
}

#[test]
fn every_test_file_has_an_expectation_and_a_test() {
    for path in test_files() {
        let expectation = expectation_of(&path);
        assert!(
            expectation.passed + expectation.failed + expectation.skipped > 0,
            "{}",
            path.display()
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("Describe "), "{}", path.display());
        assert!(text.contains("It "), "{}", path.display());
    }
}

#[test]
fn the_subset_covers_every_operator_and_command() {
    let mut all = String::new();
    for path in test_files() {
        all.push_str(&std::fs::read_to_string(path).unwrap());
    }
    for needle in [
        "Should -Be ",
        "-BeExactly",
        "-Not ",
        "-BeNullOrEmpty",
        "-BeTrue",
        "-BeFalse",
        "-BeOfType",
        "-BeGreaterThan",
        "-BeLessThan",
        "-BeGreaterOrEqual",
        "-BeLessOrEqual",
        "-Match ",
        "-MatchExactly",
        "-Like ",
        "-Contain ",
        "-HaveCount",
        "-Throw",
        "-Exist",
        "-FileContentMatch",
        "-BeIn ",
        "-HaveParameter",
        "-Invoke ",
        "BeforeAll",
        "AfterAll",
        "BeforeEach",
        "AfterEach",
        "Mock ",
        "InModuleScope",
        "-TestCases",
        "-ForEach",
        "-Skip",
        "-Tag",
        "Set-ItResult",
        "$TestDrive",
        "-ExcludeTag",
        "-PassThru",
    ] {
        assert!(all.contains(needle), "no test uses {needle}");
    }
}

#[test]
fn expected_totals_are_consistent() {
    let mut passed = 0;
    let mut failed = 0;
    let mut skipped = 0;
    for path in test_files() {
        let expectation = expectation_of(&path);
        passed += expectation.passed;
        failed += expectation.failed;
        skipped += expectation.skipped;
    }
    assert!(passed >= 100, "{passed}");
    assert!(failed >= 5, "{failed}");
    assert!(skipped >= 5, "{skipped}");
}

#[test]
#[ignore = "needs NURT_PS_BIN: the program that runs PowerShell files"]
fn subset_runs_with_the_expected_counts() {
    assert!(
        std::env::var_os(ENV_BINARY).is_some(),
        "{ENV_BINARY} is not set"
    );
    let directory = tempfile::tempdir().unwrap();
    let modules = directory.path().join("Modules");
    for (relative, text) in module_files() {
        let path = modules.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let module_path = modules.to_string_lossy().into_owned();
    let wrapper = directory.path().join("run.ps1");

    let mut mismatches = Vec::new();
    for file in test_files() {
        let expected = expectation_of(&file);
        std::fs::write(&wrapper, wrapper_script(&file, &[])).unwrap();
        let (exit_code, output) =
            run_pwsh_file_with_env(&wrapper, &[("PSModulePath", module_path.as_str())]);
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let Some(report) = parse_report(&output) else {
            mismatches.push(format!(
                "{name}: no report (exit code {exit_code}): {output}"
            ));
            continue;
        };
        let actual = Expectation {
            passed: report.passed,
            failed: report.failed,
            skipped: report.skipped,
        };
        if actual != expected {
            let failures: Vec<String> = report
                .tests
                .iter()
                .filter(|test| test.result == "Failed")
                .map(|test| test.path.clone())
                .collect();
            mismatches.push(format!(
                "{name}: expected {expected:?}, got {actual:?}; failed: {failures:?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
