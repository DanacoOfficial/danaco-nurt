// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-difftest/tests/scenarios.rs
// Responsibility:   Runs the differential scenarios below `scenarios/`.
// Dependencies:     nurt_contracts, nurt_git, nurt_git_ops
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Runs the differential scenarios below `scenarios/`.
//!
//! Arguments after `--` of `cargo test`: substrings of scenario identifiers
//! select scenarios (`--exact` requires equality, `--skip <text>` excludes);
//! `--heavy` (or `--include-ignored`) runs scenarios on heavy corpus
//! repositories; `--require-nurt` fails scenarios whose command has no
//! implementation; `--keep-failed` keeps case directories of failures;
//! `--test-threads <n>` sets the parallelism; `--list` prints the scenarios.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use nurt_git_difftest::bind::Catalog;
use nurt_git_difftest::error::DifftestError;
use nurt_git_difftest::git::{Availability, GitProgram, MINIMUM_VERSION};
use nurt_git_difftest::runner::{RunOptions, Runner, Summary, validate};
use nurt_git_difftest::scenario::{Scenario, load_all, scenario_id};
use nurt_git_difftest::stage::CommandTable;

/// Options of the command line that take a value and do not affect the run.
const IGNORED_WITH_VALUE: &[&str] = &["--format", "--color", "--logfile", "-Z"];

/// Environment variable that makes a missing `git` program a failure.
const REQUIRE_GIT_VARIABLE: &str = "NURT_DIFFTEST_REQUIRE_GIT";

#[derive(Debug, Default)]
struct Args {
    filters: Vec<String>,
    skips: Vec<String>,
    exact: bool,
    list: bool,
    require_git: bool,
    threads: Option<usize>,
    options: RunOptions,
}

impl Args {
    fn parse(mut raw: impl Iterator<Item = String>) -> Self {
        let mut args = Self {
            require_git: std::env::var(REQUIRE_GIT_VARIABLE).is_ok_and(|value| value == "1"),
            ..Self::default()
        };
        while let Some(arg) = raw.next() {
            match arg.as_str() {
                "--exact" => args.exact = true,
                "--list" => args.list = true,
                "--require-git" => args.require_git = true,
                flag if flag.starts_with("--skip=") => {
                    args.skips.push(flag["--skip=".len()..].to_owned());
                }
                flag if flag.starts_with("--test-threads=") => {
                    args.threads = flag["--test-threads=".len()..].parse().ok();
                }
                "--heavy" | "--include-ignored" | "--ignored" => args.options.heavy = true,
                "--require-nurt" => args.options.require_nurt = true,
                "--keep-failed" => args.options.keep_failed = true,
                "--skip" => args.skips.extend(raw.next()),
                "--test-threads" => args.threads = raw.next().and_then(|value| value.parse().ok()),
                flag if IGNORED_WITH_VALUE.contains(&flag) => {
                    raw.next();
                }
                flag if flag.starts_with('-') => {}
                filter => args.filters.push(filter.to_owned()),
            }
        }
        args
    }

    /// Returns `true` when an invalid file belongs to a selected scenario.
    fn selects_error(&self, root: &Path, error: &DifftestError) -> bool {
        match error {
            DifftestError::Scenario { path, .. } => {
                scenario_id(root, path).is_ok_and(|id| self.selects(&id))
            }
            _ => true,
        }
    }

    fn selects(&self, id: &str) -> bool {
        let matches = |filter: &String| {
            if self.exact {
                id == filter
            } else {
                id.contains(filter.as_str())
            }
        };
        (self.filters.is_empty() || self.filters.iter().any(matches))
            && !self.skips.iter().any(|skip| id.contains(skip.as_str()))
    }
}

/// Implementations of the commands under test, registered the way the
/// executor registers them. `git.pull` needs a fetch engine from the caller
/// and is not in the table.
fn commands() -> nurt_contracts::error::Result<CommandTable> {
    let mut table = CommandTable::new();
    nurt_git::register(&mut table)?;
    nurt_git_ops::register(&mut table)?;
    Ok(table)
}

fn main() -> ExitCode {
    let args = Args::parse(std::env::args().skip(1));
    let mut out = std::io::stdout().lock();
    let root = PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR")
            .as_deref()
            .unwrap_or(env!("CARGO_MANIFEST_DIR")),
    )
    .join("scenarios");
    let (scenarios, errors) = match load_all(&root) {
        Ok(loaded) => loaded,
        Err(error) => {
            writeln!(out, "cannot list scenarios: {error}").ok();
            return ExitCode::FAILURE;
        }
    };
    let mut invalid: Vec<String> = errors
        .iter()
        .filter(|error| args.selects_error(&root, error))
        .map(ToString::to_string)
        .collect();
    let catalog = match Catalog::git() {
        Ok(catalog) => catalog,
        Err(error) => {
            writeln!(out, "{error}").ok();
            return ExitCode::FAILURE;
        }
    };
    let mut selected: Vec<Scenario> = Vec::new();
    for scenario in scenarios
        .into_iter()
        .filter(|scenario| args.selects(&scenario.id))
    {
        match validate(&scenario, &catalog) {
            Ok(()) => selected.push(scenario),
            Err(message) => invalid.push(format!("{}: {message}", scenario.source.display())),
        }
    }
    if args.list {
        for scenario in &selected {
            writeln!(out, "{}: test", scenario.id).ok();
        }
        return ExitCode::SUCCESS;
    }
    let git = match GitProgram::locate() {
        Availability::Ready(git) => git,
        Availability::Missing => {
            writeln!(
                out,
                "skipping {} differential scenarios: git is not on the search path",
                selected.len()
            )
            .ok();
            return report_without_git(&mut out, &invalid, args.require_git);
        }
        Availability::TooOld(version) => {
            writeln!(
                out,
                "skipping {} differential scenarios: git {version} is older than {MINIMUM_VERSION}",
                selected.len()
            )
            .ok();
            return report_without_git(&mut out, &invalid, args.require_git);
        }
    };
    let table = match commands() {
        Ok(table) => table,
        Err(error) => {
            writeln!(out, "cannot register the stage implementations: {error}").ok();
            return ExitCode::FAILURE;
        }
    };
    writeln!(
        out,
        "running {} differential scenarios with git {}; nurt side: {}",
        selected.len(),
        git.version(),
        table.names().collect::<Vec<_>>().join(", ")
    )
    .ok();
    let runner = match Runner::new(git, table, args.options) {
        Ok(runner) => runner,
        Err(error) => {
            writeln!(out, "{error}").ok();
            return ExitCode::FAILURE;
        }
    };
    let threads = args
        .threads
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, usize::from));
    let outcomes = runner.run_all(&selected, threads);
    report(&mut out, &outcomes, &invalid)
}

/// Report of a run that could not start for lack of a supported `git`
/// program: a success, unless the run requires `git`.
fn report_without_git(
    out: &mut impl std::io::Write,
    invalid: &[String],
    require_git: bool,
) -> ExitCode {
    if require_git {
        writeln!(
            out,
            "no supported git program is available and the run requires one \
             (--require-git or {REQUIRE_GIT_VARIABLE}=1)"
        )
        .ok();
        let _ = report(out, &[], invalid);
        return ExitCode::FAILURE;
    }
    report(out, &[], invalid)
}

fn report(
    out: &mut impl std::io::Write,
    outcomes: &[nurt_git_difftest::runner::Outcome],
    invalid: &[String],
) -> ExitCode {
    let summary = Summary { outcomes, invalid };
    write!(out, "{summary}").ok();
    if summary.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
