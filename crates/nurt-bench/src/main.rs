// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench
// Responsibility:   Command line of the Danaco Nurt benchmark.
// Dependencies:     clap
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Command line of the Danaco Nurt benchmark.

#![forbid(unsafe_code)]

use std::fs;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use nurt_bench::analyze;
use nurt_bench::dataset;
use nurt_bench::model::ModelSpec;
use nurt_bench::oracle::{CommandOracle, DEFAULT_ORACLE_COMMAND};
use nurt_bench::protocol::Protocol;
use nurt_bench::rpc::{CommandLauncher, ServeLauncher};
use nurt_bench::runner::{RunReport, RunSettings, RunStatus, Runner};
use nurt_bench::stats::Bootstrap;
use nurt_bench::suite::compare::{self as suite_compare, FactsFile, GateStatus};
use nurt_bench::suite::definition as suite_definition;
use nurt_bench::suite::measure::{self as suite_measure, Status, SuiteSettings};
use nurt_bench::task::{self, HostOs, TaskFile};
use nurt_bench::{BenchError, Condition, Result, variants};

/// Confidence level of the intervals.
const LEVEL: f64 = 0.95;

/// Largest number of runs per task.
const MAX_SEEDS: u64 = 1000;

#[derive(Parser)]
#[command(
    name = "nurt-bench",
    version,
    about = "Run, analyse and publish the Danaco Nurt benchmark."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run tasks under one condition with one model.
    Run(RunArgs),
    /// Analyse run logs and write result tables.
    Analyze(AnalyzeArgs),
    /// Generate syntax variants B and C of the reference programs.
    Variants(VariantsArgs),
    /// Generate and validate the pair data set.
    Pairs(PairsArgs),
    /// Time command lines with several programs and compare the results.
    #[command(subcommand)]
    Suite(SuiteCommand),
}

#[derive(Subcommand)]
enum SuiteCommand {
    /// Run suites for the subjects and write one result file per subject.
    Run(SuiteRunArgs),
    /// Compare result files with the gates and write the report.
    Compare(SuiteCompareArgs),
}

#[derive(clap::Args)]
struct SuiteRunArgs {
    /// Suite file `nurt-bench-suite/1`; repeatable.
    #[arg(long = "suite", required = true)]
    suites: Vec<PathBuf>,
    /// Subjects file `nurt-bench-subjects/1`.
    #[arg(long)]
    subjects: PathBuf,
    /// Run only the subject with this name; repeatable.
    #[arg(long = "subject")]
    only_subjects: Vec<String>,
    /// Run only the scenario with this identifier; repeatable.
    #[arg(long = "scenario")]
    only_scenarios: Vec<String>,
    /// Shared work directory, the value of `{work}`.
    #[arg(long, default_value = "suite-work")]
    work: PathBuf,
    /// Directory of the suite definitions, the value of `{suites}`.
    #[arg(long, default_value = "bench/suites")]
    definitions: PathBuf,
    /// Output directory of the result files.
    #[arg(long, default_value = "suite-results")]
    out: PathBuf,
    /// Number of timed runs that replaces the number of every scenario.
    #[arg(long)]
    repeats: Option<u32>,
}

#[derive(clap::Args)]
struct SuiteCompareArgs {
    /// Directory of the result files.
    results: PathBuf,
    /// Gates file `nurt-bench-gates/1`.
    #[arg(long, default_value = "bench/suites/gates.toml")]
    gates: PathBuf,
    /// Facts file `nurt-bench-facts/1`; by default `facts.toml` in the
    /// results directory, when it exists.
    #[arg(long)]
    facts: Option<PathBuf>,
}

#[derive(clap::Args)]
struct RunArgs {
    /// Directory of the task set.
    #[arg(long, default_value = "bench/tasks")]
    tasks: PathBuf,
    /// Condition: bash, pwsh, nurt or nurt-groups.
    #[arg(long)]
    condition: Condition,
    /// Model configuration file, or mock:<file> for the mock model.
    #[arg(long)]
    model: String,
    /// Number of runs per task, with seeds 1 to N.
    #[arg(long, default_value_t = 3)]
    seeds: u64,
    /// Output directory of the run logs.
    #[arg(long, default_value = "runs")]
    out: PathBuf,
    /// Directory of the protocol files.
    #[arg(long, default_value = "bench/protocol")]
    protocol: PathBuf,
    /// Directory of the shared initial trees.
    #[arg(long, default_value = "bench/fixtures")]
    fixtures: PathBuf,
    /// Working directory of the oracle command.
    #[arg(long, default_value = "bench/oracles")]
    oracles: PathBuf,
    /// Oracle command; reads the run on standard input, writes the verdict.
    #[arg(long, default_value = DEFAULT_ORACLE_COMMAND)]
    oracle_command: String,
    /// Command that starts the server, for the Danaco Nurt conditions.
    #[arg(long)]
    nurt: Option<String>,
    /// Run only tasks whose identifier contains the text or matches the
    /// pattern with `*`; repeatable.
    #[arg(long)]
    filter: Vec<String>,
    /// Number of runs executed in parallel.
    #[arg(long, default_value_t = 1)]
    jobs: usize,
}

#[derive(clap::Args)]
struct AnalyzeArgs {
    /// Directory of the run logs.
    runs: PathBuf,
    /// Output directory of the results.
    #[arg(long, default_value = "results")]
    out: PathBuf,
    /// Number of bootstrap resamples.
    #[arg(long, default_value_t = 10_000)]
    resamples: usize,
    /// Seed of the bootstrap.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Also analyse the runs of the mock model, which are left out otherwise.
    #[arg(long)]
    include_mock: bool,
}

#[derive(clap::Args)]
struct VariantsArgs {
    /// Directory of the task set.
    #[arg(long, default_value = "bench/tasks")]
    tasks: PathBuf,
    /// Command that starts the server.
    #[arg(long)]
    nurt: String,
    /// Output file (JSON Lines).
    #[arg(long)]
    out: PathBuf,
}

#[derive(clap::Args)]
struct PairsArgs {
    /// Directory of the task set.
    #[arg(long, default_value = "bench/tasks")]
    tasks: PathBuf,
    /// Directory of the shared initial trees.
    #[arg(long, default_value = "bench/fixtures")]
    fixtures: PathBuf,
    /// Directory of the command documentation.
    #[arg(long)]
    docs: Option<PathBuf>,
    /// Habit table `nurt-bench-habits/1`; repeatable.
    #[arg(long)]
    habits: Vec<PathBuf>,
    /// Directory of run logs whose passed Danaco Nurt runs give pairs.
    #[arg(long)]
    runs: Option<PathBuf>,
    /// Write the candidates without validation.
    #[arg(long)]
    list_only: bool,
    /// Output directory.
    #[arg(long)]
    out: PathBuf,
}

/// Writes the text to the standard output.
fn say(text: &str) {
    writeln!(std::io::stdout().lock(), "{text}").ok();
}

/// Writes the text to the standard error.
fn note(text: &str) {
    writeln!(std::io::stderr().lock(), "{text}").ok();
}

/// Selects the tasks that match the filters.
fn select(tasks: Vec<TaskFile>, filters: &[String]) -> Vec<TaskFile> {
    if filters.is_empty() {
        return tasks;
    }
    tasks
        .into_iter()
        .filter(|file| {
            filters
                .iter()
                .any(|filter| task::matches_filter(&file.task.id, filter))
        })
        .collect()
}

/// Prints the progress of the run.
fn progress(report: &RunReport) {
    let status = match &report.status {
        RunStatus::Logged { outcome, passed } => {
            let outcome = serde_json::to_value(outcome)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            format!(
                "{outcome} {}",
                if *passed { "passed" } else { "not passed" }
            )
        }
        RunStatus::Existing => "complete log exists".to_owned(),
        RunStatus::Failed(message) => format!("not run: {message}"),
    };
    note(&format!("{} {status}", report.run_id));
}

/// Runs the benchmark.
fn run(args: RunArgs) -> Result<bool> {
    if args.seeds == 0 || args.seeds > MAX_SEEDS {
        return Err(BenchError::Argument(format!(
            "--seeds must be between 1 and {MAX_SEEDS}"
        )));
    }
    let tasks = select(task::load_tasks(&args.tasks)?, &args.filter);
    if tasks.is_empty() {
        return Err(BenchError::Argument(
            "no task of the task set matches; check --tasks and --filter".to_owned(),
        ));
    }
    let settings = RunSettings {
        protocol: Protocol::load(&args.protocol)?,
        condition: args.condition,
        model: ModelSpec::from_argument(&args.model)?,
        seeds: (1..=args.seeds).collect(),
        out: args.out,
        fixtures: args.fixtures,
        host: HostOs::current(),
        jobs: args.jobs,
    };
    let oracle = CommandOracle::new(&args.oracle_command, args.oracles)?;
    let launcher = args.nurt.as_deref().map(CommandLauncher::new).transpose()?;
    let runner = Runner::new(
        &settings,
        &oracle,
        launcher.as_ref().map(|l| l as &dyn ServeLauncher),
    )?;
    let summary = runner.run_series(&tasks, &progress);
    say(&format!(
        "logged {} (passed {}, errors {}), existing {}, not run {}, other platform {}",
        summary.logged,
        summary.passed,
        summary.errors,
        summary.existing,
        summary.failed,
        summary.other_platform
    ));
    Ok(summary.failed == 0)
}

/// Analyses the logged runs.
fn analyze(args: &AnalyzeArgs) -> Result<bool> {
    let bootstrap = Bootstrap {
        resamples: args.resamples,
        seed: args.seed,
        level: LEVEL,
    };
    let analysis =
        analyze::analyse_directory(&args.runs, &args.out, &bootstrap, args.include_mock)?;
    say(&format!(
        "analysed {} runs, excluded {}; results in {}",
        analysis.runs,
        analysis.excluded_errors,
        args.out.display()
    ));
    if analysis.runs == 0 {
        note("nurt-bench: no complete run log was analysed");
    }
    Ok(analysis.runs > 0)
}

/// Launches the command and connects to it.
fn launch(command: &str) -> Result<(tempfile::TempDir, nurt_bench::rpc::RpcClient)> {
    let scratch = tempfile::tempdir()
        .map_err(|error| nurt_bench::BenchError::io(&std::env::temp_dir(), error))?;
    let client = CommandLauncher::new(command)?.launch(scratch.path())?;
    Ok((scratch, client))
}

/// Writes the variants of the tasks.
fn variants(args: &VariantsArgs) -> Result<bool> {
    let tasks = task::load_tasks(&args.tasks)?;
    let (_scratch, mut client) = launch(&args.nurt)?;
    let (generated, failed) = variants::generate_file(&mut client, &tasks, &args.out)?;
    client.shutdown();
    say(&format!(
        "variants of {generated} tasks, {failed} tasks with errors"
    ));
    Ok(failed == 0)
}

/// Writes the pairs of the tasks.
fn pairs(args: &PairsArgs) -> Result<bool> {
    let tasks = task::load_tasks(&args.tasks)?;
    let mut candidates = dataset::from_tasks(&tasks, &args.fixtures)?;
    if let Some(docs) = &args.docs {
        candidates.extend(dataset::from_docs(docs)?);
    }
    for habits in &args.habits {
        candidates.extend(dataset::from_habits(habits)?);
    }
    if let Some(runs) = &args.runs {
        candidates.extend(dataset::from_runs(runs, &tasks, &args.fixtures)?);
    }
    let summary = if args.list_only {
        dataset::build(candidates, None, &args.out)?
    } else {
        let mut validator = dataset::EngineValidator::new(dataset::open_engine(None)?);
        dataset::build(candidates, Some(&mut validator), &args.out)?
    };
    for count in &summary.sources {
        let source = serde_json::to_value(count.source)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        say(&format!(
            "{source}: {} candidates, {} accepted, {} rejected",
            count.candidates, count.accepted, count.rejected
        ));
    }
    say(&format!("accepted pairs: {}", summary.accepted));
    Ok(true)
}

/// Runs the suite.
fn run_suite_command(args: &SuiteRunArgs) -> Result<bool> {
    let subjects = suite_definition::load_subjects(&args.subjects)?;
    let settings = SuiteSettings {
        suites: args.definitions.clone(),
        work: args.work.clone(),
        out: args.out.clone(),
        subjects: args.only_subjects.clone(),
        scenarios: args.only_scenarios.clone(),
        repeats: args.repeats,
    };
    let mut clean = true;
    for path in &args.suites {
        let suite = suite_definition::load_suite(path)?;
        for result in suite_measure::run_suite(&suite, &subjects, &settings)? {
            for scenario in &result.scenarios {
                say(&format!(
                    "{} {} {}: {}",
                    result.suite,
                    result.subject,
                    scenario.id,
                    suite_measure::describe(scenario)
                ));
                if scenario.status == Status::Failed {
                    clean = false;
                }
            }
        }
    }
    Ok(clean)
}

/// Compares the results of the suites.
fn compare_suites_command(args: &SuiteCompareArgs) -> Result<bool> {
    let results = suite_compare::load_results(&args.results)?;
    let reference = results
        .first()
        .map(|result| result.reference.clone())
        .ok_or_else(|| {
            BenchError::Argument("the results directory holds no result file".to_owned())
        })?;
    let gates = suite_compare::load_gates(&args.gates)?;
    let facts_path = args.facts.clone().or_else(|| {
        let default = args.results.join("facts.toml");
        default.is_file().then_some(default)
    });
    let facts = match facts_path {
        Some(path) => suite_compare::load_facts(&path)?,
        None => FactsFile::default(),
    };
    let outcomes = suite_compare::evaluate(&gates, &results, &facts, &reference);
    let report = suite_compare::render_report(&results, &outcomes, &facts, &reference);
    let markdown = args.results.join("comparison.md");
    fs::write(&markdown, &report).map_err(|error| BenchError::io(&markdown, error))?;
    let json = args.results.join("comparison.json");
    let text = serde_json::to_string_pretty(&outcomes)
        .map_err(|error| BenchError::format(&json, "comparison", error.to_string()))?;
    fs::write(&json, text + "\n").map_err(|error| BenchError::io(&json, error))?;
    say(&report);
    let gates_hold = outcomes
        .iter()
        .all(|outcome| outcome.status != GateStatus::Fail);
    Ok(gates_hold && suite_compare::output_differences(&results, &reference).is_empty())
}

/// Runs the program and returns the exit code.
fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Run(args) => run(args),
        Command::Analyze(args) => analyze(&args),
        Command::Variants(args) => variants(&args),
        Command::Pairs(args) => pairs(&args),
        Command::Suite(SuiteCommand::Run(args)) => run_suite_command(&args),
        Command::Suite(SuiteCommand::Compare(args)) => compare_suites_command(&args),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            note(&format!("nurt-bench: {error}"));
            ExitCode::FAILURE
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
