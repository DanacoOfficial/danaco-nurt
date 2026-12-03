// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-bench::shell-replacement
// Responsibility:   Command line of the measures M1 to M3 of the shell replacement.
// Dependencies:     clap
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Command line of the measures M1 to M3 of the shell replacement.
//!
//! ```text
//! shell-replacement --corpus tests/corpus [--nurt PATH] [--jobs N]
//!                   [--json FILE] [--text FILE] [--check-tasks] [--limit N]
//! ```
//!
//! Without `--json` and `--text` the text report goes to the standard output.
//! `--nurt` defaults to the environment variable `NURT_BIN` and then to
//! `nurt`.

#![forbid(unsafe_code)]

use std::fs;
use std::io::Write as _;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use nurt_bench::replacement::{Options, render_json, render_text, run};
use nurt_bench::{BenchError, Result};

/// Number of threads when the machine does not report its parallelism.
const DEFAULT_JOBS: usize = 4;

#[derive(Parser)]
#[command(
    name = "shell-replacement",
    version,
    about = "Measure how far Danaco Nurt replaces bash and PowerShell (M1 to M3)."
)]
struct Cli {
    /// Corpus directory with agent-commands, scripts and reference-tasks.
    #[arg(long)]
    corpus: PathBuf,
    /// The nurt executable; the environment variable NURT_BIN, then `nurt`.
    #[arg(long)]
    nurt: Option<PathBuf>,
    /// Number of threads that call nurt; the result does not depend on it.
    #[arg(long)]
    jobs: Option<usize>,
    /// File that receives the JSON report.
    #[arg(long)]
    json: Option<PathBuf>,
    /// File that receives the text report.
    #[arg(long)]
    text: Option<PathBuf>,
    /// Check every Nurt call of the reference tasks with `nurt check -e`.
    #[arg(long)]
    check_tasks: bool,
    /// Measure only the first N commands and scripts; 0 measures all.
    #[arg(long, default_value_t = 0)]
    limit: usize,
}

fn execute(cli: Cli) -> Result<()> {
    let nurt = cli
        .nurt
        .or_else(|| std::env::var_os("NURT_BIN").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("nurt"));
    let jobs = cli.jobs.unwrap_or_else(|| {
        std::thread::available_parallelism().map_or(DEFAULT_JOBS, NonZeroUsize::get)
    });
    let options = Options {
        corpus: cli.corpus,
        nurt,
        jobs,
        check_tasks: cli.check_tasks,
        limit: cli.limit,
    };
    let report = run(&options)?;
    let text = render_text(&report);
    if let Some(path) = &cli.json {
        fs::write(path, render_json(&report)?).map_err(|source| BenchError::io(path, source))?;
    }
    if let Some(path) = &cli.text {
        fs::write(path, &text).map_err(|source| BenchError::io(path, source))?;
    }
    if cli.json.is_none() && cli.text.is_none() {
        std::io::stdout()
            .write_all(text.as_bytes())
            .map_err(|source| BenchError::io(Path::new("standard output"), source))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    match execute(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "shell-replacement: {error}");
            ExitCode::FAILURE
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
