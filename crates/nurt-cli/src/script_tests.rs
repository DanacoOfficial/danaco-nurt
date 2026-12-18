// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::script_tests
// Responsibility:   The subcommand `test`: tests of programs written in Nurt, with assertions, a report and an exit code.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The subcommand `test`: tests of programs written in Nurt.
//!
//! A test file is a program of the language, by convention named
//! `NAME.test.nurt`. Every function `define test_NAME() { … }` without
//! parameters is one test; a file without such a function is one test that
//! passes when the program ends without an error. A test runs as the program
//! of the file followed by the call of the function, as `nurt run` runs a
//! program file (a body that changes more than one thing is a `steps` block),
//! in a sandbox: a fresh
//! directory is the `base` of the call, so relative paths of the test lead into
//! it, and the session of the call is undone with `undo session: true` and the
//! directory is removed when the test ends. The assertions are the stages
//! `assert` and `verify` of the language: a test fails with the error of the
//! first one that does not hold.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nurt_contracts::envelope::{OutputFormat, Request, RequestOptions, Verbosity};
use serde_json::{Value as Json, json};

use crate::app::{CliError, Context, Io};
use crate::args::{self, TEST_FLAGS};
use crate::commands::{read_text, without_shebang};
use crate::{EngineSource, exit};

/// Suffix of a file of tests found in a directory.
pub const TEST_SUFFIX: &str = ".test.nurt";

/// Prefix of the name of a function that is a test.
pub const TEST_PREFIX: &str = "test_";

/// Directories that the search of test files does not enter.
const SKIPPED_DIRECTORIES: &[&str] = &["node_modules", "target"];

/// Options of `test` that the common parser of options does not know.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestOptions {
    /// Text that the name of a test must contain.
    pub filter: Option<String>,
    /// Time limit of one test, in the notation of the call option `timeout`.
    pub timeout: Option<String>,
    /// Stop after the first failed test.
    pub bail: bool,
    /// List the tests and do not run them.
    pub list: bool,
}

/// One test: a function of a file, or the whole file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    /// Path of the file as given or found.
    pub file: PathBuf,
    /// Name of the function; `None` for a file that is one test.
    pub name: Option<String>,
}

impl Case {
    /// Name shown in the report: `file::name`, or the file.
    #[must_use]
    pub fn label(&self) -> String {
        let file = self.file.to_string_lossy().replace('\\', "/");
        match &self.name {
            Some(name) => format!("{file}::{name}"),
            None => file,
        }
    }
}

/// Result of one test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// The test that ran.
    pub label: String,
    /// The test passed.
    pub passed: bool,
    /// Time the test took.
    pub elapsed: Duration,
    /// Code and message of the error that failed the test.
    pub error: Option<String>,
}

/// Splits the options of `test` from the arguments.
///
/// # Errors
///
/// Returns a usage error for an option without its value.
pub fn split_options(args: &[String]) -> Result<(TestOptions, Vec<String>), CliError> {
    let mut options = TestOptions::default();
    let mut rest = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_owned())),
            _ => (arg.as_str(), None),
        };
        match name {
            "--bail" | "--list" => {
                if inline.is_some() {
                    return Err(CliError::Usage(format!("option `{name}` takes no value")));
                }
                if name == "--bail" {
                    options.bail = true;
                } else {
                    options.list = true;
                }
            }
            "--filter" | "--timeout" => {
                let value = match inline {
                    Some(value) => value,
                    None => iter
                        .next()
                        .cloned()
                        .ok_or_else(|| CliError::Usage(format!("option `{name}` needs a value")))?,
                };
                if name == "--filter" {
                    options.filter = Some(value);
                } else {
                    options.timeout = Some(value);
                }
            }
            _ => rest.push(arg.clone()),
        }
    }
    Ok((options, rest))
}

/// Names of the tests of a program: the functions `define test_NAME()` that
/// start a line and take no parameters.
#[must_use]
pub fn test_names(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("define ")?.trim_start();
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let after = rest.get(name.len()..)?.trim_start();
            let parameters = after.strip_prefix('(')?.trim_start();
            (name.starts_with(TEST_PREFIX) && parameters.starts_with(')')).then_some(name)
        })
        .collect()
}

/// Collects the files of tests: a file as it is, a directory with its files
/// named `*.test.nurt` at any depth, in the order of their names.
///
/// # Errors
///
/// Returns a failure for a path that cannot be read.
pub fn collect_files(path: &Path, files: &mut Vec<PathBuf>) -> Result<(), CliError> {
    let unreadable = |error: std::io::Error| {
        CliError::Failure(format!("cannot read `{}`: {error}", path.display()))
    };
    let metadata = std::fs::metadata(path).map_err(unreadable)?;
    if metadata.is_file() {
        files.push(path.to_path_buf());
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(path)
        .map_err(unreadable)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    for entry in entries {
        let name = entry
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if entry.is_dir() {
            if !name.starts_with('.') && !SKIPPED_DIRECTORIES.contains(&name.as_str()) {
                collect_files(&entry, files)?;
            }
        } else if name.ends_with(TEST_SUFFIX) {
            files.push(entry);
        }
    }
    Ok(())
}

/// Program of a test: the text of the file and, for a function, its call.
#[must_use]
pub fn program_of(text: &str, name: Option<&str>) -> String {
    let body = without_shebang(text);
    match name {
        Some(name) => format!("{body}\n{name}()\n"),
        None => body.to_owned(),
    }
}

/// Returns the path of the sandbox directory of the case.
fn sandbox_directory(index: usize) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    std::env::temp_dir().join(format!("nurt-test-{}-{nanos}-{index}", std::process::id()))
}

/// Returns the path in the form that the language uses.
fn language_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Runs the case with the text and returns its verdict.
fn run_case(
    context: &Context,
    case: &Case,
    text: &str,
    options: &TestOptions,
    index: usize,
) -> Verdict {
    let label = case.label();
    let sandbox = sandbox_directory(index);
    if let Err(error) = std::fs::create_dir_all(&sandbox) {
        return Verdict {
            label,
            passed: false,
            elapsed: Duration::ZERO,
            error: Some(format!("cannot create the sandbox: {error}")),
        };
    }
    let session = format!("nurt-test-{}-{index}", std::process::id());
    let request =
        Request::program(program_of(text, case.name.as_deref())).with_options(RequestOptions {
            base: Some(language_path(&sandbox)),
            session: Some(session.clone()),
            timeout: options.timeout.clone(),
            ..RequestOptions::default()
        });
    let started = Instant::now();
    let response = context.engine.run(&request);
    let elapsed = started.elapsed();
    let passed = exit::for_report(&response.report) == exit::SUCCESS;
    let error = if passed {
        None
    } else {
        Some(match &response.report.error {
            Some(error) => format!("{}: {}", error.code, error.message),
            None => "the program did not end".to_owned(),
        })
    };
    // The time limit of the test bounds the cleanup as well: a session whose
    // undo takes longer leaves its sandbox to the removal of the directory.
    let undo = Request::program("undo session: true").with_options(RequestOptions {
        session: Some(session),
        timeout: options.timeout.clone(),
        ..RequestOptions::default()
    });
    _ = context.engine.run(&undo);
    std::fs::remove_dir_all(&sandbox).ok();
    Verdict {
        label,
        passed,
        elapsed,
        error,
    }
}

/// Converts the elapsed time to milliseconds.
fn milliseconds(elapsed: Duration) -> u64 {
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}

/// Text of the report. `detailed` lists the passed tests too.
#[must_use]
pub fn render_text(verdicts: &[Verdict], elapsed: Duration, detailed: bool) -> String {
    let mut lines = Vec::new();
    for verdict in verdicts {
        if verdict.passed {
            if detailed {
                lines.push(format!(
                    "PASS {} ({} ms)",
                    verdict.label,
                    milliseconds(verdict.elapsed)
                ));
            }
        } else {
            lines.push(format!(
                "FAIL {} ({} ms)",
                verdict.label,
                milliseconds(verdict.elapsed)
            ));
            if let Some(error) = &verdict.error {
                lines.push(format!("     {error}"));
            }
        }
    }
    let failed = verdicts.iter().filter(|verdict| !verdict.passed).count();
    let passed = verdicts.len() - failed;
    lines.push(format!(
        "tests: {passed} passed, {failed} failed ({} total, {} ms)",
        verdicts.len(),
        milliseconds(elapsed)
    ));
    lines.join("\n")
}

/// Document of the report in the format `json`.
#[must_use]
pub fn render_json(verdicts: &[Verdict], elapsed: Duration) -> Json {
    let failed = verdicts.iter().filter(|verdict| !verdict.passed).count();
    let tests: Vec<Json> = verdicts
        .iter()
        .map(|verdict| {
            let mut test = json!({
                "name": verdict.label,
                "status": if verdict.passed { "passed" } else { "failed" },
                "elapsed_ms": milliseconds(verdict.elapsed),
            });
            if let (Some(error), Some(object)) = (&verdict.error, test.as_object_mut()) {
                object.insert("error".to_owned(), Json::String(error.clone()));
            }
            test
        })
        .collect();
    json!({
        "passed": verdicts.len() - failed,
        "failed": failed,
        "total": verdicts.len(),
        "elapsed_ms": milliseconds(elapsed),
        "tests": tests,
    })
}

/// Reads the test files under `paths` and returns a case for each named test of a file, or one case for a file that names none, with the text of the file.
///
/// # Errors
///
/// Returns the reason a path or a file cannot be read.
fn collect_cases(paths: &[PathBuf], io: &mut Io<'_>) -> Result<Vec<(Case, String)>, CliError> {
    let mut files = Vec::new();
    for path in paths {
        collect_files(path, &mut files)?;
    }
    let mut cases: Vec<(Case, String)> = Vec::new();
    for file in files {
        let text = read_text(&file.to_string_lossy(), io)?;
        let names = test_names(&text);
        if names.is_empty() {
            cases.push((Case { file, name: None }, text));
        } else {
            for name in names {
                cases.push((
                    Case {
                        file: file.clone(),
                        name: Some(name),
                    },
                    text.clone(),
                ));
            }
        }
    }
    Ok(cases)
}

/// Runs `nurt test [--filter TEXT] [--timeout T] [--bail] [--list]
/// [--json | --format F] [--verbosity V] [PATH…]`.
///
/// # Errors
///
/// Returns the reason the command did not complete: a usage error, a path
/// that cannot be read or the absence of tests.
pub fn run(args: &[String], io: &mut Io<'_>, source: &dyn EngineSource) -> Result<u8, CliError> {
    let (options, rest) = split_options(args)?;
    let (flags, words) = args::parse_flags(&rest, TEST_FLAGS, true)?;
    let paths: Vec<PathBuf> = if words.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        words.iter().map(PathBuf::from).collect()
    };
    let mut cases = collect_cases(&paths, io)?;
    if let Some(filter) = &options.filter {
        cases.retain(|(case, _)| case.label().contains(filter.as_str()));
    }
    if cases.is_empty() {
        return Err(CliError::Failure("no tests found".to_owned()));
    }
    if options.list {
        for (case, _) in &cases {
            writeln!(io.out, "{}", case.label())?;
        }
        return Ok(exit::SUCCESS);
    }
    let context = Context::open(io.terminal, source)?;
    let started = Instant::now();
    let mut verdicts = Vec::new();
    for (index, (case, text)) in cases.iter().enumerate() {
        let verdict = run_case(&context, case, text, &options, index);
        let failed = !verdict.passed;
        verdicts.push(verdict);
        if failed && options.bail {
            break;
        }
    }
    let elapsed = started.elapsed();
    let report = match flags.format {
        Some(OutputFormat::Json) => render_json(&verdicts, elapsed).to_string(),
        _ => render_text(
            &verdicts,
            elapsed,
            flags.verbosity == Some(Verbosity::Detailed),
        ),
    };
    writeln!(io.out, "{report}")?;
    if verdicts.iter().all(|verdict| verdict.passed) {
        Ok(exit::SUCCESS)
    } else {
        Ok(exit::FAILURE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Splits the text into words.
    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    /// Covers the case: the functions without parameters that start with test are the tests.
    #[test]
    fn the_functions_without_parameters_that_start_with_test_are_the_tests() {
        let text = "define test_one() {\n}\ndefine helper() {\n}\ndefine test_two ( ) {\n}\n\
                    define test_with(x: int) {\n}\n  define test_indented() {\n}\n";
        assert_eq!(test_names(text), ["test_one", "test_two"]);
    }

    /// Covers the case: a text without definitions has no tests.
    #[test]
    fn a_text_without_definitions_has_no_tests() {
        assert!(test_names("find \"/a\" |> count\n").is_empty());
    }

    /// Covers the case: the options of test are split from the rest.
    #[test]
    fn the_options_of_test_are_split_from_the_rest() {
        let (options, rest) = split_options(&words(
            "--filter=copy --bail dir --timeout 5s --list --json",
        ))
        .unwrap();
        assert_eq!(options.filter.as_deref(), Some("copy"));
        assert_eq!(options.timeout.as_deref(), Some("5s"));
        assert!(options.bail && options.list);
        assert_eq!(rest, words("dir --json"));
    }

    /// Covers the case: an option without a value is a usage error.
    #[test]
    fn an_option_without_a_value_is_a_usage_error() {
        assert!(matches!(
            split_options(&words("--filter")),
            Err(CliError::Usage(_))
        ));
        assert!(matches!(
            split_options(&words("--bail=1")),
            Err(CliError::Usage(_))
        ));
    }

    /// Covers the case: the program of a test calls the function after the definitions.
    #[test]
    fn the_program_of_a_test_calls_the_function_after_the_definitions() {
        let text = "#!/usr/bin/env nurt\ndefine test_a() {\n}\n";
        let program = program_of(text, Some("test_a"));
        assert!(program.starts_with('\n'));
        assert!(program.ends_with("\ntest_a()\n"));
        assert_eq!(program_of("find \"/a\"\n", None), "find \"/a\"\n");
    }

    /// Covers the case: a directory yields the test files in name order and skips other files.
    #[test]
    fn a_directory_yields_the_test_files_in_name_order_and_skips_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::create_dir_all(root.join("node_modules")).unwrap();
        for file in [
            "z.test.nurt",
            "a.test.nurt",
            "plain.nurt",
            "b/c.test.nurt",
            ".hidden/h.test.nurt",
            "node_modules/n.test.nurt",
        ] {
            std::fs::write(root.join(file), "evaluate 1\n").unwrap();
        }
        let mut files = Vec::new();
        collect_files(root, &mut files).unwrap();
        let names: Vec<String> = files
            .iter()
            .map(|file| {
                file.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(names, ["a.test.nurt", "b/c.test.nurt", "z.test.nurt"]);
    }

    /// Covers the case: a file given by name is taken whatever its name.
    #[test]
    fn a_file_given_by_name_is_taken_whatever_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("check.nurt");
        std::fs::write(&file, "evaluate 1\n").unwrap();
        let mut files = Vec::new();
        collect_files(&file, &mut files).unwrap();
        assert_eq!(files, [file]);
    }

    /// Covers the case: a missing path is a failure.
    #[test]
    fn a_missing_path_is_a_failure() {
        let mut files = Vec::new();
        let missing = Path::new("/nurt-test-path-that-does-not-exist");
        assert!(matches!(
            collect_files(missing, &mut files),
            Err(CliError::Failure(_))
        ));
    }

    /// Builds the verdict with the label.
    fn verdict(label: &str, passed: bool) -> Verdict {
        Verdict {
            label: label.to_owned(),
            passed,
            elapsed: Duration::from_millis(7),
            error: (!passed).then(|| "E_ASSERT: count 0 is not 1".to_owned()),
        }
    }

    /// Covers the case: the text report lists failures and ends with the counts.
    #[test]
    fn the_text_report_lists_failures_and_ends_with_the_counts() {
        let verdicts = [verdict("a::test_x", true), verdict("a::test_y", false)];
        let text = render_text(&verdicts, Duration::from_millis(20), false);
        assert_eq!(
            text,
            "FAIL a::test_y (7 ms)\n     E_ASSERT: count 0 is not 1\n\
             tests: 1 passed, 1 failed (2 total, 20 ms)"
        );
        let detailed = render_text(&verdicts, Duration::from_millis(20), true);
        assert!(detailed.starts_with("PASS a::test_x (7 ms)\n"));
    }

    /// Covers the case: the json report has the counts and every test.
    #[test]
    fn the_json_report_has_the_counts_and_every_test() {
        let verdicts = [verdict("a::test_x", true), verdict("a::test_y", false)];
        let report = render_json(&verdicts, Duration::from_millis(20));
        assert_eq!(report["passed"], 1);
        assert_eq!(report["failed"], 1);
        assert_eq!(report["total"], 2);
        assert_eq!(report["tests"][0]["status"], "passed");
        assert_eq!(report["tests"][1]["status"], "failed");
        assert_eq!(report["tests"][1]["error"], "E_ASSERT: count 0 is not 1");
        assert!(report["tests"][0].get("error").is_none());
    }

    /// Covers the case: the label names the file and the function.
    #[test]
    fn the_label_names_the_file_and_the_function() {
        let case = Case {
            file: PathBuf::from("tests/a.test.nurt"),
            name: Some("test_x".to_owned()),
        };
        assert_eq!(case.label(), "tests/a.test.nurt::test_x");
        let whole = Case {
            file: PathBuf::from("tests/a.test.nurt"),
            name: None,
        };
        assert_eq!(whole.label(), "tests/a.test.nurt");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
