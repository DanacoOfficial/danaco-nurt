// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js-test262 (binary)
// Responsibility:   The command line of the test262 runner: options, parallel run, summary and baseline check.
// Dependencies:     nurt-js-test262, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `nurt-js-test262 --root <test262> [options]`
//!
//! | Option | Effect |
//! |---|---|
//! | `--root <dir>` | the checkout of `tc39/test262` (required) |
//! | `--filter <text>` | runs the tests whose relative path contains the text; repeatable |
//! | `--baseline <file>` | skips the listed tests and fails when fewer tests pass than the baseline records |
//! | `--write-baseline <file>` | writes a baseline with the count of passed tests and the skipped tests of the run |
//! | `--threads <n>` | parallel workers (default: the count of processors) |
//! | `--timeout-ms <n>` | time limit of one form of a test (default 10000) |
//! | `--json <file>` | writes the outcome of every test |
//!
//! The exit code is 0, 1 for a regression against the baseline, 2 for a usage
//! error.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::cognitive_complexity,
    reason = "the runner is a command-line program whose report is its output"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nurt_js_test262::runner::{Outcome, run_test};
use nurt_js_test262::{Baseline, Skipped, relative_path, select};

struct Options {
    root: PathBuf,
    filters: Vec<String>,
    baseline: Option<PathBuf>,
    write_baseline: Option<PathBuf>,
    threads: usize,
    timeout: Duration,
    json: Option<PathBuf>,
}

/// Parses the options of the command line.
fn parse_options() -> Result<Options, String> {
    let mut options = Options {
        root: PathBuf::new(),
        filters: Vec::new(),
        baseline: None,
        write_baseline: None,
        threads: std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get),
        timeout: Duration::from_secs(10),
        json: None,
    };
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = || {
            arguments
                .next()
                .ok_or_else(|| format!("{argument} needs a value"))
        };
        match argument.as_str() {
            "--root" => options.root = PathBuf::from(value()?),
            "--filter" => options.filters.push(value()?),
            "--baseline" => options.baseline = Some(PathBuf::from(value()?)),
            "--write-baseline" => options.write_baseline = Some(PathBuf::from(value()?)),
            "--threads" => {
                options.threads = value()?
                    .parse()
                    .map_err(|_| "--threads needs a number".to_owned())?
            }
            "--timeout-ms" => {
                options.timeout = Duration::from_millis(
                    value()?
                        .parse()
                        .map_err(|_| "--timeout-ms needs a number".to_owned())?,
                );
            }
            "--json" => options.json = Some(PathBuf::from(value()?)),
            "--help" | "-h" => return Err(String::new()),
            other => return Err(format!("unknown option {other}")),
        }
    }
    if options.root.as_os_str().is_empty() {
        return Err("--root is required".to_owned());
    }
    options.threads = options.threads.max(1);
    Ok(options)
}

/// Runs the selected tests and prints the summary.
fn main() {
    let options = match parse_options() {
        Ok(options) => options,
        Err(message) => {
            if !message.is_empty() {
                eprintln!("nurt-js-test262: {message}");
            }
            eprintln!(
                "usage: nurt-js-test262 --root <test262> [--filter <text>] [--baseline <file>] [--write-baseline <file>] [--threads <n>] [--timeout-ms <n>] [--json <file>]"
            );
            std::process::exit(2);
        }
    };
    let baseline = match &options.baseline {
        Some(path) => match Baseline::read(path) {
            Ok(baseline) => Some(baseline),
            Err(message) => {
                eprintln!("nurt-js-test262: {message}");
                std::process::exit(2);
            }
        },
        None => None,
    };
    let tests = select(&options.root, &options.filters);
    let queue = Arc::new(Mutex::new(tests.into_iter()));
    let results: Arc<Mutex<BTreeMap<String, Outcome>>> = Arc::new(Mutex::new(BTreeMap::new()));
    let mut workers = Vec::new();
    for _ in 0..options.threads {
        let queue = queue.clone();
        let results = results.clone();
        let root = options.root.clone();
        let timeout = options.timeout;
        let skipped: Vec<String> = baseline
            .as_ref()
            .map(|baseline| {
                baseline
                    .skip
                    .iter()
                    .map(|entry| entry.path.clone())
                    .collect()
            })
            .unwrap_or_default();
        let worker = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                loop {
                    let next = queue
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .next();
                    let Some(path) = next else {
                        return;
                    };
                    let relative = relative_path(&root, &path);
                    let outcome = if skipped.contains(&relative) {
                        Outcome::Skip("baseline".to_owned())
                    } else {
                        let test_root = root.clone();
                        let test_path = path.clone();
                        std::thread::Builder::new()
                            .stack_size(64 * 1024 * 1024)
                            .spawn(move || run_test(&test_root, &test_path, timeout))
                            .ok()
                            .and_then(|handle| handle.join().ok())
                            .unwrap_or_else(|| Outcome::Fail("the engine crashed".to_owned()))
                    };
                    results
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .insert(relative, outcome);
                }
            });
        if let Ok(worker) = worker {
            workers.push(worker);
        }
    }
    for worker in workers {
        worker.join().ok();
    }
    let results = results
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let mut passed = 0_u64;
    let mut failed = 0_u64;
    let mut skipped = 0_u64;
    let mut core_total = 0_u64;
    let mut core_passed = 0_u64;
    for (path, outcome) in &results {
        let core = path.starts_with("test/language") || path.starts_with("test/built-ins");
        match outcome {
            Outcome::Pass => {
                passed += 1;
                if core {
                    core_passed += 1;
                    core_total += 1;
                }
            }
            Outcome::Fail(_) => {
                failed += 1;
                if core {
                    core_total += 1;
                }
            }
            Outcome::Skip(_) => skipped += 1,
        }
    }
    if let Some(path) = &options.json {
        let map: serde_json::Map<String, serde_json::Value> = results
            .iter()
            .map(|(test, outcome)| {
                let value = match outcome {
                    Outcome::Pass => serde_json::json!({"result": "pass"}),
                    Outcome::Fail(reason) => {
                        serde_json::json!({"result": "fail", "reason": reason})
                    }
                    Outcome::Skip(reason) => {
                        serde_json::json!({"result": "skip", "reason": reason})
                    }
                };
                (test.clone(), value)
            })
            .collect();
        if let Err(error) =
            std::fs::write(path, serde_json::to_string_pretty(&map).unwrap_or_default())
        {
            eprintln!("nurt-js-test262: {}: {error}", path.display());
        }
    }
    let percent = if core_total == 0 {
        0.0
    } else {
        core_passed as f64 * 100.0 / core_total as f64
    };
    println!(
        "passed {passed}, failed {failed}, skipped {skipped}; language and built-ins: {percent:.1} percent"
    );
    if let Some(path) = &options.write_baseline {
        let written = Baseline {
            format: "nurt-test262-baseline/1".to_owned(),
            commit: baseline
                .as_ref()
                .map(|baseline| baseline.commit.clone())
                .unwrap_or_default(),
            passed,
            skip: results
                .iter()
                .filter_map(|(test, outcome)| match outcome {
                    Outcome::Skip(reason) => Some(Skipped {
                        path: test.clone(),
                        reason: reason.clone(),
                    }),
                    _ => None,
                })
                .collect(),
        };
        if let Err(message) = written.write(path) {
            eprintln!("nurt-js-test262: {message}");
        }
    }
    if let Some(baseline) = &baseline
        && options.filters.is_empty()
        && passed < baseline.passed
    {
        eprintln!(
            "nurt-js-test262: {passed} tests passed, the baseline records {}",
            baseline.passed
        );
        std::process::exit(1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
