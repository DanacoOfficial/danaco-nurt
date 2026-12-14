// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-pester::tests::pester_upstream
// Responsibility:   Runs the upstream PowerShell tests (layer T1) and compares the result with the expectations.
// Dependencies:     tempfile, toml
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Layer T1 of the conformance corpus: the tests of `PowerShell/PowerShell` at
//! the tag `v7.5.0`.
//!
//! The ignored test downloads the tests with Git into a temporary directory,
//! runs every file of the selected directories with the built-in Pester module
//! through [`harness::run_pwsh_file`], removes the excluded tags and compares
//! the outcome with `tests/ps/xfail.toml` and `tests/ps/must-pass.toml`. The
//! other tests check the helpers and the expectation files without the
//! interpreter.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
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

use harness::{
    EXCLUDED_TAGS, Entry, FileRun, Report, TestOutcome, collect_t1_files, fetch_upstream,
    has_excluded_marker, is_t1_path, judge, parse_entries, parse_report, run_pwsh_file,
    wrapper_script,
};

/// Tag of the upstream repository the tests are taken from.
const UPSTREAM_TAG: &str = "v7.5.0";

/// Environment variable that turns the gates G1 and G2 into assertions.
const ENV_ENFORCE_GATES: &str = "NURT_PS_ENFORCE_GATES";

fn corpus_file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("ps")
        .join(name)
}

fn entry(file: &str, name: &str) -> Entry {
    Entry {
        file: file.to_owned(),
        name: name.to_owned(),
        reason: "test".to_owned(),
    }
}

fn test(path: &str, result: &str) -> TestOutcome {
    TestOutcome {
        path: path.to_owned(),
        result: result.to_owned(),
    }
}

fn run_of(file: &str, tests: Vec<TestOutcome>) -> FileRun {
    let count = |result: &str| tests.iter().filter(|test| test.result == result).count();
    let report = Report {
        passed: count("Passed"),
        failed: count("Failed"),
        skipped: count("Skipped"),
        not_run: count("NotRun"),
        tests: tests.clone(),
    };
    FileRun {
        file: file.to_owned(),
        report: Some(report),
        exit_code: 0,
        output: String::new(),
    }
}

#[test]
fn report_lines_are_parsed() {
    let output = "noise\nPESTER_TEST\tPassed\tA > b\nPESTER_TEST\tFailed\tA > c\r\n\
                  PESTER_RESULT\t1\t1\t0\t2\n";
    let report = parse_report(output).unwrap();
    assert_eq!(
        (report.passed, report.failed, report.skipped, report.not_run),
        (1, 1, 0, 2)
    );
    assert_eq!(
        report.tests,
        [test("A > b", "Passed"), test("A > c", "Failed")]
    );
}

#[test]
fn output_without_a_summary_has_no_report() {
    assert_eq!(parse_report("PESTER_TEST\tPassed\tA > b\n"), None);
    assert_eq!(parse_report(""), None);
}

#[test]
fn summary_with_a_bad_number_has_no_report() {
    assert_eq!(parse_report("PESTER_RESULT\t1\tx\t0\t0\n"), None);
}

#[test]
fn entry_matches_a_name_or_every_test_of_the_file() {
    let named = entry("a/B.Tests.ps1", "Describe > It");
    assert!(named.matches("a/B.Tests.ps1", "Describe > It"));
    assert!(!named.matches("a/B.Tests.ps1", "Describe > Other"));
    assert!(!named.matches("a/C.Tests.ps1", "Describe > It"));
    let whole = entry("a/B.Tests.ps1", "*");
    assert!(whole.matches("a/B.Tests.ps1", "Anything > goes"));
}

#[test]
fn entries_are_read_from_a_table() {
    let text = "[[xfail]]\nfile = \"a.Tests.ps1\"\nname = \"X > y\"\nreason = \"why\"\n\n\
                [[xfail]]\nfile = \"b.Tests.ps1\"\n";
    let entries = parse_entries(text, "xfail").unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].name, "X > y");
    assert_eq!(entries[0].reason, "why");
    assert_eq!(entries[1].name, "*");
}

#[test]
fn empty_array_and_missing_table_give_no_entries() {
    assert!(parse_entries("xfail = []\n", "xfail").unwrap().is_empty());
    assert!(parse_entries("other = 1\n", "xfail").unwrap().is_empty());
}

#[test]
fn entry_without_a_file_is_an_error() {
    let text = "[[xfail]]\nname = \"x\"\n";
    assert!(parse_entries(text, "xfail").is_err());
    assert!(parse_entries("xfail = 3\n", "xfail").is_err());
    assert!(parse_entries("[[xfail", "xfail").is_err());
}

#[test]
fn judge_accepts_expected_failures_and_passes() {
    let runs = [run_of(
        "Language/Operators/A.Tests.ps1",
        vec![test("D > ok", "Passed"), test("D > bad", "Failed")],
    )];
    let xfail = [entry("Language/Operators/A.Tests.ps1", "D > bad")];
    let verdict = judge(&runs, &xfail, &[]);
    assert!(verdict.g3_holds(), "{verdict:?}");
}

#[test]
fn judge_reports_an_unexpected_failure() {
    let runs = [run_of(
        "Language/Parser/A.Tests.ps1",
        vec![test("D > bad", "Failed")],
    )];
    let verdict = judge(&runs, &[], &[]);
    assert_eq!(
        verdict.unexpected_failures,
        ["Language/Parser/A.Tests.ps1 :: D > bad"]
    );
    assert!(!verdict.g3_holds());
}

#[test]
fn judge_reports_an_unexpected_pass() {
    let runs = [run_of(
        "engine/Basic/A.Tests.ps1",
        vec![test("D > ok", "Passed")],
    )];
    let xfail = [entry("engine/Basic/A.Tests.ps1", "D > ok")];
    let verdict = judge(&runs, &xfail, &[]);
    assert_eq!(
        verdict.unexpected_passes,
        ["engine/Basic/A.Tests.ps1 :: D > ok"]
    );
}

#[test]
fn judge_reports_a_whole_file_that_passes_although_it_is_listed() {
    let runs = [run_of(
        "engine/Basic/A.Tests.ps1",
        vec![test("D > ok", "Passed")],
    )];
    let xfail = [entry("engine/Basic/A.Tests.ps1", "*")];
    let verdict = judge(&runs, &xfail, &[]);
    assert_eq!(verdict.unexpected_passes.len(), 1);
}

#[test]
fn judge_accepts_a_listed_file_with_one_failure() {
    let runs = [run_of(
        "engine/Basic/A.Tests.ps1",
        vec![test("D > ok", "Passed"), test("D > bad", "Failed")],
    )];
    let xfail = [entry("engine/Basic/A.Tests.ps1", "*")];
    assert!(judge(&runs, &xfail, &[]).g3_holds());
}

#[test]
fn judge_reports_a_missing_report() {
    let runs = [FileRun {
        file: "engine/Basic/A.Tests.ps1".to_owned(),
        report: None,
        exit_code: 7,
        output: String::new(),
    }];
    let verdict = judge(&runs, &[], &[]);
    assert_eq!(verdict.unexpected_failures.len(), 1);
    assert!(verdict.unexpected_failures[0].contains("exit code 7"));
    let listed = judge(&runs, &[entry("engine/Basic/A.Tests.ps1", "*")], &[]);
    assert!(listed.g3_holds());
}

#[test]
fn judge_requires_the_must_pass_tests_to_pass() {
    let runs = [run_of(
        "Language/Scripting/A.Tests.ps1",
        vec![test("D > ok", "Passed"), test("D > bad", "Failed")],
    )];
    let xfail = [entry("Language/Scripting/A.Tests.ps1", "D > bad")];
    let required = [entry("Language/Scripting/A.Tests.ps1", "*")];
    let verdict = judge(&runs, &xfail, &required);
    assert_eq!(
        verdict.must_pass_failures,
        ["Language/Scripting/A.Tests.ps1 :: D > bad"]
    );
}

#[test]
fn judge_reports_a_required_test_that_did_not_run() {
    let verdict = judge(
        &[],
        &[],
        &[entry("Language/Scripting/Missing.Tests.ps1", "*")],
    );
    assert_eq!(verdict.must_pass_failures.len(), 1);
    assert!(verdict.must_pass_failures[0].contains("no test ran"));
}

#[test]
fn judge_counts_the_gates() {
    let runs = [
        run_of(
            "Language/Parser/A.Tests.ps1",
            vec![
                test("a", "Passed"),
                test("b", "Passed"),
                test("c", "Passed"),
                test("d", "Failed"),
            ],
        ),
        run_of(
            "engine/Basic/B.Tests.ps1",
            vec![test("e", "Passed"), test("f", "Skipped")],
        ),
    ];
    let xfail = [entry("Language/Parser/A.Tests.ps1", "d")];
    let verdict = judge(&runs, &xfail, &[]);
    assert!((verdict.g1_percent() - 75.0).abs() < 1e-9);
    assert!((verdict.g2_percent() - 80.0).abs() < 1e-9);
}

#[test]
fn gates_of_an_empty_run_are_full() {
    let verdict = judge(&[], &[], &[]);
    assert!((verdict.g1_percent() - 100.0).abs() < 1e-9);
    assert!((verdict.g2_percent() - 100.0).abs() < 1e-9);
}

#[test]
fn t1_paths_are_selected_by_directory() {
    assert!(is_t1_path(
        "Language/Operators/ComparisonOperator.Tests.ps1"
    ));
    assert!(is_t1_path(
        "Modules/Microsoft.PowerShell.Utility/Get-Date.Tests.ps1"
    ));
    assert!(is_t1_path("engine/Basic/Basic.Tests.ps1"));
    assert!(is_t1_path("Language/Interop/Other/A.Tests.ps1"));
}

#[test]
fn t1_paths_leave_out_dotnet_and_other_directories() {
    assert!(!is_t1_path("Language/Interop/DotNet/A.Tests.ps1"));
    assert!(!is_t1_path("Language/Operators/helper.ps1"));
    assert!(!is_t1_path("Host/A.Tests.ps1"));
    assert!(!is_t1_path("engine/Remoting/A.Tests.ps1"));
}

#[test]
fn files_with_excluded_features_are_marked() {
    assert!(has_excluded_marker("Add-Type -TypeDefinition $code"));
    assert!(has_excluded_marker(
        "New-Object -ComObject Shell.Application"
    ));
    assert!(has_excluded_marker("[System.Reflection.Assembly]::Load()"));
    assert!(has_excluded_marker("powershell.exe -Command 1"));
    assert!(!has_excluded_marker("Get-ChildItem | Select-Object Name"));
}

#[test]
fn collected_files_skip_excluded_and_foreign_files() {
    let directory = tempfile::tempdir().unwrap();
    let write = |relative: &str, text: &str| {
        let path = directory.path().join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("Language/Operators/Keep.Tests.ps1", "Describe 'x' { }");
    write(
        "Language/Operators/Drop.Tests.ps1",
        "Add-Type -TypeDefinition 'x'",
    );
    write("Language/Operators/Helper.ps1", "function Get-X { }");
    write("Host/Other.Tests.ps1", "Describe 'y' { }");
    write("Language/Interop/DotNet/Net.Tests.ps1", "Describe 'z' { }");
    assert_eq!(
        collect_t1_files(directory.path()),
        ["Language/Operators/Keep.Tests.ps1"]
    );
}

#[test]
fn wrapper_imports_the_module_and_prints_the_report() {
    let script = wrapper_script(Path::new("/t/it's.Tests.ps1"), &EXCLUDED_TAGS);
    assert!(script.starts_with("Import-Module Pester\n"));
    assert!(script.contains("-Path '/t/it''s.Tests.ps1'"));
    assert!(script.contains("-ExcludeTag @('RequireAdminOnWindows', 'RequireSudoOnUnix', 'Slow')"));
    assert!(script.contains("PESTER_TEST`t"));
    assert!(script.contains("PESTER_RESULT`t$($run.PassedCount)"));
}

#[test]
fn expectation_files_of_the_corpus_are_valid() {
    let xfail_text = std::fs::read_to_string(corpus_file("xfail.toml")).unwrap();
    let must_text = std::fs::read_to_string(corpus_file("must-pass.toml")).unwrap();
    let xfail = parse_entries(&xfail_text, "xfail").unwrap();
    let must_pass = parse_entries(&must_text, "must_pass").unwrap();
    assert!(!must_pass.is_empty());
    for entry in &must_pass {
        assert!(entry.file.ends_with(".Tests.ps1"), "{}", entry.file);
        assert!(is_t1_path(&entry.file), "{}", entry.file);
        assert!(!entry.reason.is_empty(), "{}", entry.file);
    }
    for entry in &xfail {
        assert!(!entry.reason.is_empty(), "{}", entry.file);
        assert!(
            !must_pass
                .iter()
                .any(|required| required.file == entry.file && required.name == entry.name),
            "{} is in both lists",
            entry.file
        );
    }
}

#[test]
#[ignore = "downloads PowerShell/PowerShell v7.5.0 with git and needs NURT_PS_BIN"]
fn upstream_tests_match_the_expectations() {
    let directory = tempfile::tempdir().unwrap();
    let root = fetch_upstream(&directory.path().join("upstream"), UPSTREAM_TAG).unwrap();
    let files = collect_t1_files(&root);
    assert!(
        !files.is_empty(),
        "no test file found in {}",
        root.display()
    );

    let wrapper = directory.path().join("run-pester.ps1");
    let mut runs = Vec::new();
    for file in &files {
        std::fs::write(&wrapper, wrapper_script(&root.join(file), &EXCLUDED_TAGS)).unwrap();
        let (exit_code, output) = run_pwsh_file(&wrapper);
        runs.push(FileRun {
            file: file.clone(),
            report: parse_report(&output),
            exit_code,
            output,
        });
    }

    let xfail_text = std::fs::read_to_string(corpus_file("xfail.toml")).unwrap();
    let must_text = std::fs::read_to_string(corpus_file("must-pass.toml")).unwrap();
    let xfail = parse_entries(&xfail_text, "xfail").unwrap();
    let must_pass = parse_entries(&must_text, "must_pass").unwrap();
    let verdict = judge(&runs, &xfail, &must_pass);

    println!(
        "files {} · G1 {:.1} percent · G2 {:.1} percent",
        files.len(),
        verdict.g1_percent(),
        verdict.g2_percent()
    );
    assert!(verdict.g3_holds(), "{verdict:#?}");
    if std::env::var(ENV_ENFORCE_GATES).is_ok_and(|value| value == "1") {
        assert!(
            verdict.g1_percent() >= 70.0,
            "gate G1: {:.1}",
            verdict.g1_percent()
        );
        assert!(
            verdict.g2_percent() >= 90.0,
            "gate G2: {:.1}",
            verdict.g2_percent()
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
